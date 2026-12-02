//! At overview zoom, a long page or a group of boards can occupy less GPU
//! memory than the window. Keep that artwork in document coordinates and
//! move its texture instead of repopulating viewport strips on a fast drag.

use super::{canvas_pan_cache::CanvasPanCache, paint_pan_cache::expanded_rect, WidgetHostNative};
use crate::backend::NativeFrameBackend;
use op_editor_core::agent_indicators::{self, AgentIndicators};
use op_editor_ui::widgets::{CanvasViewport, PaintCx};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};

#[cfg(test)]
#[path = "canvas_overview_pan_tests.rs"]
mod tests;

const MAX_OVERVIEW_ZOOM: f32 = 0.25;
pub(super) const MAX_TEXTURE_EDGE: f32 = 4096.0;
pub(super) const MAX_TEXTURE_PIXELS: f32 = 6_000_000.0;
// Keep device fringes and nominal paint overhangs inside the backing.
const EDGE_PAD: f32 = 16.0;
const RASTER_SETTLE_MS: u64 = 72;
const RASTER_SETTLE_CAP_MS: u64 = 150;

#[derive(Default)]
pub(super) struct OverviewPan {
    // Outer None means the scene hasn't been probed yet; inner None
    // means it was empty/invalid, too simple, or had a live shader.
    extent: Option<Option<Rect>>,
    raster: Option<Raster>,
    refresh: Option<RasterRefresh>,
}

struct RasterRefresh {
    first: u64,
    latest_generation: u64,
    due: u64,
}

#[derive(Clone)]
pub(super) struct Raster {
    image: skia_safe::Image,
    rect: Rect,
    viewport_rect: Rect,
    origin: Point2D,
    zoom: f32,
    dpi: f32,
    background: Color,
    assets: u64,
    document: (u64, u64),
}

impl Raster {
    /// Promote an already drawn viewport backing to a read-only source
    /// for the static part of a drag. Its padding is not automatically
    /// valid just because the underlying surface has room for it.
    pub(super) fn settled_viewport(
        cache: &mut CanvasPanCache,
        document: (u64, u64),
        camera: &op_editor_core::Viewport,
    ) -> Option<Self> {
        let stamp = cache.artwork?;
        if stamp.document != document || cache.zoom != camera.zoom || !cache.sharp {
            return None;
        }
        let offset = Point2D::new(camera.pan_x, camera.pan_y) - cache.pan;
        let visible_origin = cache.rect.origin - offset;
        let coverage = cache
            .coverage
            .unwrap_or_else(|| expanded_rect(cache.rect, cache.margin));
        if !offset.is_finite()
            || !coverage.origin.cmple(visible_origin).all()
            || !(coverage.origin + coverage.size)
                .cmpge(visible_origin + cache.rect.size)
                .all()
        {
            return None;
        }
        Some(Self {
            image: cache.surface.image_snapshot(),
            rect: expanded_rect(cache.rect, cache.margin),
            viewport_rect: cache.rect,
            origin: cache.rect.origin + cache.pan,
            zoom: cache.zoom,
            dpi: cache.dpi,
            assets: cache.raster_generation,
            background: stamp.background,
            document,
        })
    }

    fn destination(&self, origin: Point2D, zoom: f32) -> Rect {
        let scale = zoom / self.zoom;
        Rect {
            origin: origin + (self.rect.origin - self.origin) * scale,
            size: self.rect.size * scale,
        }
    }

    pub(super) fn stationary_drag_view(
        &self,
        rect: Rect,
        origin: Point2D,
        zoom: f32,
        dpi: f32,
        assets: u64,
        background: Color,
    ) -> Option<(&skia_safe::Image, Rect)> {
        let shift = (origin - self.origin) * dpi;
        // Reuse only a 1:1, device-aligned view. A filtered or stale atlas
        // would introduce a seam where the old source position is repaired.
        (self.viewport_rect == rect
            && self.zoom == zoom
            && self.dpi == dpi
            && self.assets == assets
            && self.background == background
            && shift.is_finite()
            && (shift - shift.round()).abs().max_element() <= 0.001)
            .then(|| (&self.image, self.destination(origin, zoom)))
    }
}

impl OverviewPan {
    pub(super) fn stationary_drag_source(&self, document: (u64, u64)) -> Option<Raster> {
        self.raster
            .as_ref()
            .filter(|raster| raster.document == document)
            .cloned()
    }

    fn defer_changed_rasters(&mut self, now: u64, generation: u64) -> bool {
        let pending = self.refresh.get_or_insert_with(|| RasterRefresh {
            first: now,
            latest_generation: generation,
            due: now.saturating_add(RASTER_SETTLE_MS),
        });
        if pending.latest_generation != generation {
            pending.latest_generation = generation;
            pending.due = now
                .saturating_add(RASTER_SETTLE_MS)
                .min(pending.first.saturating_add(RASTER_SETTLE_CAP_MS));
        }
        now < pending.due
    }
}

impl WidgetHostNative {
    pub(super) fn overview_pan_retained(&self) -> bool {
        self.overview_pan.raster.is_some()
    }

    pub(super) fn drop_overview_pan_raster(&mut self) {
        self.overview_pan.raster = None;
        self.overview_pan.refresh = None;
    }

    pub(super) fn overview_asset_refresh_deadline(&self) -> Option<u64> {
        (!self.fast_interaction_active())
            .then(|| {
                self.overview_pan
                    .refresh
                    .as_ref()
                    .map(|pending| pending.due)
            })
            .flatten()
    }

    pub(super) fn paint_overview_pan(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        dpi: f32,
    ) -> bool {
        let camera = self.editor_state.viewport;
        let zooming = self.fast_interaction_active() && self.last_gesture_was_zoom;
        if camera.zoom > MAX_OVERVIEW_ZOOM && !zooming {
            self.drop_overview_pan_raster();
            return false;
        }
        if !zooming
            && self.pan_cache.as_ref().is_some_and(|c| c.from_rigid_drop)
            && self.pan_cache_offset(rect, dpi).is_some()
        {
            self.overview_pan.refresh = None;
            return false;
        }
        if !self.canvas_scene_stable_for_pan()
            || self.handle_drag.is_some()
            || self.scale_gesture.is_some()
            || self.rotate_drag.is_some()
            || self.create_drag.is_some()
            || op_editor_ui::widgets::host_canvas_geometry::motion_timeline_shown(
                &self.editor_state,
            )
        {
            self.drop_overview_pan_raster();
            return false;
        }
        let indicators = agent_indicators::snapshot_at_if_active(self.now_ms);
        // The planning cursor is chrome. In contrast, node reveals, pulses
        // and generation scans affect actual artwork and need a live paint.
        if indicators.as_ref().is_some_and(agent_changes_artwork) {
            self.drop_overview_pan_raster();
            return false;
        }
        if self.overview_pan.extent.is_none() && !self.pan_scene_worth_caching() {
            self.overview_pan.extent = Some(None);
        }
        if self.overview_pan.extent == Some(None) {
            return false;
        }

        let mut canvas = CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
        if !canvas.can_cache_overview_artwork() {
            self.overview_pan.refresh = None;
            return false;
        }
        canvas.now_ms = self.now_ms;
        canvas.set_move_layout_stable(self.move_layout_is_stable());
        canvas.set_professional_paint_details(&self.scene_cache);
        let origin = rect.origin + Point2D::new(camera.pan_x, camera.pan_y);
        let assets = frame.raster_generation();
        let compatible = self.overview_pan.raster.as_ref().filter(|raster| {
            let ratio = camera.zoom / raster.zoom;
            raster.dpi == dpi
                && raster.viewport_rect == rect
                && raster.background == canvas.canvas_background
                && if zooming {
                    (0.2..=5.0).contains(&ratio)
                } else {
                    raster.zoom == camera.zoom
                }
        });
        let hot = self.fast_interaction_active();
        let reusable = match compatible {
            Some(raster) if raster.assets != assets => {
                // PNGs and screenshots settle asynchronously in batches. At
                // the same scale the existing atlas remains safe to present
                // while they arrive. A new document, font layout, view size
                // or scale still requires its own raster immediately.
                self.overview_pan.defer_changed_rasters(self.now_ms, assets) || hot
            }
            Some(_) => {
                self.overview_pan.refresh = None;
                true
            }
            None => {
                self.overview_pan.refresh = None;
                false
            }
        };

        if !reusable {
            if zooming {
                // Never synchronously regenerate a texture for each pinch
                // sample. With no compatible bitmap, use the normal path.
                return false;
            }
            self.overview_pan.raster = None;
            self.overview_pan.refresh = None;
            let extent = *self
                .overview_pan
                .extent
                .get_or_insert_with(|| canvas.overview_artwork_bounds());
            let Some(capture) =
                extent.and_then(|bounds| projected_texture(bounds, origin, camera.zoom, rect, dpi))
            else {
                return false;
            };
            if op_editor_ui::widgets::browser_canvas::intersection(capture, rect).is_some() {
                canvas.offset_paint_origin(
                    rect.origin.x - capture.origin.x,
                    rect.origin.y - capture.origin.y,
                );
                let (layer, animated) = op_editor_ui::shader_clock::probe_detached_paint(|| {
                    frame.render_offscreen_layer(capture, 0.0, |off| {
                        canvas.paint_overview_artwork(&mut PaintCx { backend: off }, capture);
                    })
                });
                canvas.offset_paint_origin(
                    capture.origin.x - rect.origin.x,
                    capture.origin.y - rect.origin.y,
                );
                if animated {
                    // The extent includes previously offscreen content.
                    self.overview_pan.extent = Some(None);
                    return false;
                }
                let Some(mut layer) = layer else {
                    return false;
                };
                self.overview_pan.raster = Some(Raster {
                    image: layer.image_snapshot(),
                    rect: capture,
                    viewport_rect: rect,
                    origin,
                    zoom: camera.zoom,
                    dpi,
                    background: canvas.canvas_background,
                    assets: frame.raster_generation(),
                    document: (
                        self.editor_state.document_generation(),
                        self.editor_state.document_revision(),
                    ),
                });
                self.pan_cache_builds = self.pan_cache_builds.wrapping_add(1);
            }
        }

        frame.fill_rect(rect, canvas.canvas_background);
        if let Some(raster) = &self.overview_pan.raster {
            frame.draw_offscreen_layer_to(
                &raster.image,
                rect,
                raster.destination(origin, camera.zoom),
            );
            self.pan_cache_blits = self.pan_cache_blits.wrapping_add(1);
            self.degraded_canvas_on_screen = raster.zoom != camera.zoom || raster.assets != assets;
        }
        canvas.fast_interaction = self.canvas_fast_interaction_active();
        canvas.paint_overview_chrome(&mut PaintCx { backend: frame }, rect, indicators.as_ref());
        // Keep at most one resident canvas bitmap.
        self.drop_viewport_pan_cache();
        true
    }
}

pub(super) fn agent_changes_artwork(indicators: &AgentIndicators) -> bool {
    !indicators.frames.is_empty()
        || !indicators.nodes.is_empty()
        || !indicators.previews.is_empty()
        || !indicators.reveals.is_empty()
}

pub(super) fn projected_texture(
    bounds: Rect,
    origin: Point2D,
    zoom: f32,
    viewport: Rect,
    dpi: f32,
) -> Option<Rect> {
    let limit = (viewport.size.x * viewport.size.y * dpi * dpi).min(MAX_TEXTURE_PIXELS);
    let (rect, device_size) = projected_extent(bounds, origin, zoom, dpi)?;
    (device_size.max_element() <= MAX_TEXTURE_EDGE && device_size.x * device_size.y <= limit)
        .then_some(rect)
}

/// Device-aligned visual extent. Unlike a backing allocation, its size can
/// exceed the texture budget; a moving layer may only need a window into it.
pub(super) fn projected_extent(
    bounds: Rect,
    origin: Point2D,
    zoom: f32,
    dpi: f32,
) -> Option<(Rect, Point2D)> {
    let start = origin + bounds.origin * zoom;
    let end = start + bounds.size * zoom;
    let lo = ((start - Point2D::splat(EDGE_PAD)) * dpi).floor();
    let hi = ((end + Point2D::splat(EDGE_PAD)) * dpi).ceil();
    let size = hi - lo;
    (dpi.is_finite() && dpi > 0.0 && lo.is_finite() && hi.is_finite() && size.min_element() > 0.0)
        .then(|| {
            (
                Rect {
                    origin: lo / dpi,
                    size: size / dpi,
                },
                size,
            )
        })
}
