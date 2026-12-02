//! At overview zoom, a long page or a group of boards can occupy less GPU
//! memory than the window. Keep that artwork in document coordinates and
//! move its texture instead of repopulating viewport strips on a fast drag.

use super::WidgetHostNative;
use crate::backend::NativeFrameBackend;
use op_editor_core::agent_indicators::{self, AgentIndicators};
use op_editor_ui::widgets::{CanvasViewport, PaintCx};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};

#[cfg(test)]
#[path = "canvas_overview_pan_tests.rs"]
mod tests;

const MAX_OVERVIEW_ZOOM: f32 = 0.25;
const MAX_TEXTURE_EDGE: f32 = 4096.0;
const MAX_TEXTURE_PIXELS: f32 = 6_000_000.0;
// Keep device fringes and nominal paint overhangs inside the backing.
const EDGE_PAD: f32 = 16.0;

#[derive(Default)]
pub(super) struct OverviewPan {
    // Outer None means the scene hasn't been probed yet; inner None
    // means it was empty/invalid, too simple, or had a live shader.
    extent: Option<Option<Rect>>,
    raster: Option<Raster>,
}

struct Raster {
    image: skia_safe::Image,
    rect: Rect,
    viewport_rect: Rect,
    origin: Point2D,
    zoom: f32,
    dpi: f32,
    background: Color,
    assets: u64,
}

impl Raster {
    fn destination(&self, origin: Point2D, zoom: f32) -> Rect {
        let scale = zoom / self.zoom;
        Rect {
            origin: origin + (self.rect.origin - self.origin) * scale,
            size: self.rect.size * scale,
        }
    }
}

impl WidgetHostNative {
    pub(super) fn overview_pan_retained(&self) -> bool {
        self.overview_pan.raster.is_some()
    }

    pub(super) fn drop_overview_pan_raster(&mut self) {
        self.overview_pan.raster = None;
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
            self.overview_pan.raster = None;
            return false;
        }
        if !self.canvas_scene_stable_for_pan()
            || self.handle_drag.is_some()
            || self.rotate_drag.is_some()
            || self.create_drag.is_some()
        {
            self.overview_pan.raster = None;
            return false;
        }
        let indicators = agent_indicators::snapshot_at_if_active(self.now_ms);
        // The planning cursor is chrome. In contrast, node reveals, pulses
        // and generation scans affect actual artwork and need a live paint.
        if indicators.as_ref().is_some_and(agent_changes_artwork) {
            self.overview_pan.raster = None;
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
            return false;
        }
        canvas.now_ms = self.now_ms;
        let origin = rect.origin + Point2D::new(camera.pan_x, camera.pan_y);
        let assets = frame.raster_generation();
        let reusable = self.overview_pan.raster.as_ref().is_some_and(|raster| {
            let ratio = camera.zoom / raster.zoom;
            raster.dpi == dpi
                && raster.viewport_rect == rect
                && raster.background == canvas.canvas_background
                && if zooming {
                    (0.2..=5.0).contains(&ratio)
                } else {
                    raster.zoom == camera.zoom
                        && (raster.assets == assets || self.fast_interaction_active())
                }
        });

        if !reusable {
            if zooming {
                // Never synchronously regenerate a texture for each pinch
                // sample. With no compatible bitmap, use the normal path.
                return false;
            }
            self.overview_pan.raster = None;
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
                canvas.set_professional_paint_details(&self.scene_cache);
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
        canvas.paint_overview_chrome(&mut PaintCx { backend: frame }, rect, indicators.as_ref());
        // Keep at most one resident canvas bitmap.
        self.drop_viewport_pan_cache();
        true
    }
}

fn agent_changes_artwork(indicators: &AgentIndicators) -> bool {
    !indicators.frames.is_empty()
        || !indicators.nodes.is_empty()
        || !indicators.previews.is_empty()
        || !indicators.reveals.is_empty()
}

fn projected_texture(
    bounds: Rect,
    origin: Point2D,
    zoom: f32,
    viewport: Rect,
    dpi: f32,
) -> Option<Rect> {
    let limit = (viewport.size.x * viewport.size.y * dpi * dpi).min(MAX_TEXTURE_PIXELS);
    let start = origin + bounds.origin * zoom;
    let end = start + bounds.size * zoom;
    let lo = ((start - Point2D::splat(EDGE_PAD)) * dpi).floor();
    let hi = ((end + Point2D::splat(EDGE_PAD)) * dpi).ceil();
    let size = hi - lo;
    (lo.is_finite()
        && hi.is_finite()
        && size.min_element() > 0.0
        && size.max_element() <= MAX_TEXTURE_EDGE
        && size.x * size.y <= limit)
        .then(|| Rect {
            origin: lo / dpi,
            size: size / dpi,
        })
}
