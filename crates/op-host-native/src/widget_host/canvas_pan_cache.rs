//! Pan bitmap cache on `WidgetHostNative`.
//!
//! During a live pan gesture the whole `CanvasViewport::paint` output is
//! translation-covariant: every doc-anchored visual (nodes, grid, frame
//! labels, selection chrome) moves rigidly with the pan. So the first
//! hot frame renders the canvas region — grown by [`PAN_CACHE_MARGIN`]
//! on every side — into an offscreen layer, and every following
//! pure-pan frame blits that layer at the pan delta instead of
//! re-submitting the scene (measured ~230 ms/frame on a zoomed-out
//! 38k-node document). Any editor-state mutation, zoom change, resize,
//! or margin exhaustion drops the cache; the gesture-end frame repaints
//! at full quality and releases the layer.

use super::WidgetHostNative;
use crate::backend::NativeFrameBackend;
use op_editor_ui::widgets::{CanvasViewport, PaintCx, Widget};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};

/// Overdraw margin (logical px) rendered beyond the visible canvas on
/// every side. A pan can travel this far before content runs out.
pub(in crate::widget_host) const PAN_CACHE_MARGIN: f32 = 256.0;
const MAX_SEEDED_MARGIN: f32 = 384.0;
const MAX_SEEDED_PIXELS: f32 = 16_000_000.0;

/// Once the accumulated pan exceeds this, the cache scrolls in place —
/// the surviving pixels shift by a whole-device-pixel delta and only
/// the newly exposed strip repaints (culled to the strip). Strip cost
/// is dominated by the fixed per-refresh overhead (scene traversal +
/// an extra render-target submit), so refreshing less often with a
/// wider strip beats frequent narrow refreshes; 3/4 of the margin
/// still leaves headroom against a fast pan outrunning the content.
pub(in crate::widget_host) const PAN_CACHE_SCROLL_THRESHOLD: f32 = PAN_CACHE_MARGIN * 0.75;

pub(in crate::widget_host) struct CanvasPanCache {
    /// Offscreen layer holding the rendered canvas region + margins.
    pub surface: skia_safe::Surface,
    /// Logical preallocated padding. Large settled scenes use the extra
    /// pixel budget to keep more of a fast reversal in the same backing.
    pub margin: f32,
    /// For settled artwork-only captures, chrome is never baked into
    /// the backing. A compatible view also seeds a subsequent node drag.
    pub artwork: Option<PanArtworkStamp>,
    /// A settled drop already provided valid viewport pixels. Do not replace
    /// them with a newly rasterized whole-scene overview at low zoom.
    pub from_rigid_drop: bool,
    /// Viewport zoom at capture — any change invalidates.
    pub zoom: f32,
    /// Canvas region at capture — a resize / sidebar toggle invalidates.
    pub rect: Rect,
    /// Viewport pan the surface content is anchored to — the blit
    /// offset is measured from it; a scroll refresh advances it.
    pub pan: Point2D,
    /// DPI at capture — a monitor change invalidates.
    pub dpi: f32,
    /// Whether the VISIBLE region holds full-quality content (the
    /// progressive gesture-end restore repaints it tile by tile).
    /// Degraded content only ever shows mid-gesture.
    pub sharp: bool,
    /// A settled paint can seed the cache with only the viewport. Outside
    /// these bounds no pixels have been painted yet. `None` means the whole
    /// expanded surface is available (the usual gesture-built cache).
    pub coverage: Option<Rect>,
    /// Installed-raster generation baked into the layer. Image decodes
    /// land on a worker AFTER the frame that queued them, and they
    /// mutate no editor state, so nothing else would ever invalidate
    /// the layer — the rest-time restore watches this stamp and
    /// repaints the visible tiles when it moves.
    pub raster_generation: u64,
    /// Canvas hover id on a legacy artwork-plus-chrome backing.
    /// Artwork-only caches ignore it and draw fresh chrome.
    pub hovered: Option<op_editor_core::NodeId>,
}

#[derive(Clone, Copy)]
pub(super) struct PanArtworkStamp {
    pub document: (u64, u64),
    pub background: Color,
}

/// Progressive gesture-end quality restore: the visible region splits
/// into horizontal tiles, one repainted at FULL quality per frame while
/// the (still mostly degraded) layer keeps blitting — no single frame
/// pays the whole-canvas repaint.
pub(in crate::widget_host) struct PanCacheRestore {
    pub tiles: Vec<Rect>,
    pub next: usize,
}

/// How many tiles the visible region splits into for the progressive
/// restore. Each tile costs roughly `full_paint / tiles` per frame.
pub(in crate::widget_host) const PAN_CACHE_RESTORE_TILES: usize = 6;

impl WidgetHostNative {
    /// Whether the current frame may serve or build the pan cache.
    /// Conservative: any time-driven canvas animation opts out so a
    /// blitted frame can never freeze it visibly.
    pub(in crate::widget_host) fn pan_cache_usable(&self) -> bool {
        self.fast_interaction_active() && self.pan_cache_content_static()
    }

    pub(in crate::widget_host) fn pan_cache_content_static(&self) -> bool {
        self.canvas_scene_stable_for_pan()
            && op_editor_core::agent_indicators::snapshot_at_if_active(self.now_ms).is_none()
    }

    pub(super) fn canvas_scene_stable_for_pan(&self) -> bool {
        !op_editor_ui::widgets::editor_pixel_grid_active(&self.editor_state)
            && self.preview.is_none()
            && self
                .layout_transition
                .as_ref()
                .is_none_or(|transition| !transition.is_active(self.now_ms))
            && self.editor_state.canvas_write_activity()
                .is_none_or(|writes| writes.deadline_ms(self.now_ms).is_none())
            && self.node_drag.is_none()
            && self.move_selection.is_none()
            && self.marquee_drag.is_none()
            && self.editor_state.ui.text_editing.is_none()
            && self.editor_state.editor_ui.starter_ghost.is_none()
            // A blitted layer would freeze an animated shader fill, or the
            // canvas under a playing motion timeline.
            && !op_editor_ui::shader_clock::animated_shader_on_screen()
            && !op_editor_ui::widgets::canvas_paint_scene::motion_timeline_playing(
                &self.editor_state,
            )
    }

    /// For a large static scene, keep the settled paint and reuse that same
    /// work on the first gesture. Pay for the margins only as they appear.
    pub(in crate::widget_host) fn seed_pan_cache_margin(
        &self,
        rect: Rect,
        dpi: f32,
    ) -> Option<f32> {
        if self.pan_cache.is_some()
            || self.overview_pan_retained()
            || self.canvas_fast_interaction_active()
            || !self.pan_cache_content_static()
        {
            return None;
        }
        let margin = settled_seed_margin(rect, dpi)?;
        self.pan_scene_worth_caching().then_some(margin)
    }

    pub(super) fn pan_scene_worth_caching(&self) -> bool {
        use op_editor_ui::layout_scene::SceneNode;
        // Small documents don't need a second resident surface at rest.
        fn consume(nodes: &[SceneNode], remaining: &mut usize) -> bool {
            for node in nodes.iter().filter(|node| !node.hidden) {
                *remaining -= 1;
                if *remaining == 0 || consume(&node.children, remaining) {
                    return true;
                }
            }
            false
        }
        self.layout_scene
            .active_page()
            .is_some_and(|page| consume(&page.children, &mut 900))
    }

    /// Blit offset for a cache hit: the pan delta since capture, if the
    /// cache matches this frame's viewport and stays within the margin.
    pub(in crate::widget_host) fn pan_cache_offset(&self, rect: Rect, dpi: f32) -> Option<Point2D> {
        let margin = self.pan_cache.as_ref()?.margin;
        self.pan_cache_translation(rect, dpi)
            .filter(|offset| offset.abs().max_element() <= margin)
    }

    pub(super) fn pan_cache_translation(&self, rect: Rect, dpi: f32) -> Option<Point2D> {
        let cache = self.pan_cache.as_ref()?;
        let viewport = &self.editor_state.viewport;
        if cache.zoom != viewport.zoom || cache.rect != rect || cache.dpi != dpi {
            return None;
        }
        let offset = Point2D::new(viewport.pan_x, viewport.pan_y) - cache.pan;
        offset.is_finite().then_some(offset)
    }

    /// Drop the cached layer (editor-state mutation etc.) and any
    /// in-flight progressive restore over it.
    pub(in crate::widget_host) fn drop_pan_cache(&mut self) {
        self.drop_viewport_pan_cache();
        self.overview_pan = Default::default();
        self.rigid_drag_raster = Default::default();
        self.moving_raster_warmup.clear();
    }

    pub(super) fn drop_viewport_pan_cache(&mut self) {
        self.pan_cache = None;
        self.pan_cache_restore = None;
    }

    pub(super) fn drop_baked_hover_pan_cache(&mut self) {
        if self
            .pan_cache
            .as_ref()
            .is_some_and(|cache| cache.artwork.is_none())
        {
            self.drop_viewport_pan_cache();
        }
    }

    /// Native Browser chrome can change without a document or selection edit.
    pub fn sync_browser_canvas_chrome(&mut self, live: bool) {
        use op_editor_core::browser_layer;
        let previous = browser_layer::inline_active(&self.editor_state);
        browser_layer::set_inline_active(&mut self.editor_state, live);
        if previous != browser_layer::inline_active(&self.editor_state) {
            self.drop_pan_cache();
        }
    }

    /// Store a freshly rendered layer stamped with this frame's state.
    pub(in crate::widget_host) fn store_pan_cache(
        &mut self,
        surface: skia_safe::Surface,
        rect: Rect,
        dpi: f32,
        margin: f32,
        raster_generation: u64,
    ) {
        self.drop_overview_pan_raster();
        self.pan_cache_builds = self.pan_cache_builds.wrapping_add(1);
        let ui = &self.editor_state.editor_ui;
        let hovered = ui
            .chat_team_result_hover
            .as_ref()
            .or(ui.canvas_hover_node.as_ref())
            .cloned();
        let viewport = &self.editor_state.viewport;
        self.pan_cache = Some(CanvasPanCache {
            surface,
            margin,
            artwork: None,
            from_rigid_drop: false,
            zoom: viewport.zoom,
            rect,
            pan: Point2D::new(viewport.pan_x, viewport.pan_y),
            dpi,
            // Layers are built mid-gesture in degrade mode.
            sharp: false,
            coverage: None,
            raster_generation,
            hovered,
        });
    }

    pub(super) fn present_new_pan_cache(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        mut surface: skia_safe::Surface,
        rect: Rect,
        margin: f32,
        seeded: bool,
        artwork_background: Option<Color>,
    ) {
        frame.draw_offscreen_layer(&surface.image_snapshot(), rect, margin, Point2D::ZERO);
        self.store_pan_cache(
            surface,
            rect,
            frame.dpi_scale(),
            margin,
            frame.raster_generation(),
        );
        let document = (
            self.editor_state.document_generation(),
            self.editor_state.document_revision(),
        );
        if let Some(cache) = self.pan_cache.as_mut().filter(|_| seeded) {
            cache.coverage = Some(rect);
            cache.sharp = true;
            cache.artwork = artwork_background.map(|background| PanArtworkStamp {
                document,
                background,
            });
        }
        if artwork_background.is_some() {
            self.paint_retained_pan_chrome(frame, rect);
        }
    }

    /// Approximate-zoom blit destination: when only the ZOOM differs
    /// from capture (same rect / dpi), the layer content maps onto the
    /// current frame through the affine
    /// `T(w) = rect.origin + pan1 + (w - rect.origin - pan0) * s`
    /// with `s = zoom1 / zoom0` — so a zoom tick can draw the cached
    /// bitmap scaled (Figma-style soft zoom) instead of re-rendering
    /// the scene. Beyond 5× in either direction the approximation is
    /// too blurry/pixelated; the caller falls back to a direct paint.
    pub(in crate::widget_host) fn pan_cache_zoom_dst(&self, rect: Rect, dpi: f32) -> Option<Rect> {
        let cache = self.pan_cache.as_ref()?;
        let viewport = &self.editor_state.viewport;
        if cache.rect != rect || cache.dpi != dpi || cache.zoom <= 0.0 {
            return None;
        }
        let s = viewport.zoom / cache.zoom;
        if !s.is_finite() || !(0.2..=5.0).contains(&s) {
            return None;
        }
        let m = cache.margin;
        if let Some(coverage) = cache.coverage {
            let at = |screen: f32, left: f32, pan: f32, previous_pan: f32| {
                left + (screen - left - pan) / s + previous_pan
            };
            let x = at(rect.origin.x, rect.origin.x, viewport.pan_x, cache.pan.x);
            let y = at(rect.origin.y, rect.origin.y, viewport.pan_y, cache.pan.y);
            if x < coverage.origin.x
                || y < coverage.origin.y
                || x + rect.size.x / s > coverage.origin.x + coverage.size.x
                || y + rect.size.y / s > coverage.origin.y + coverage.size.y
            {
                return None;
            }
        }
        Some(Rect {
            origin: Point2D::new(
                rect.origin.x + viewport.pan_x + (-m - cache.pan.x) * s,
                rect.origin.y + viewport.pan_y + (-m - cache.pan.y) * s,
            ),
            size: Point2D::new((rect.size.x + m * 2.0) * s, (rect.size.y + m * 2.0) * s),
        })
    }

    /// Blit the resident cache scaled to `dst` (approximate zoom).
    pub(in crate::widget_host) fn blit_pan_cache_scaled(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        dst: Rect,
    ) {
        let Some(cache) = self.pan_cache.as_mut() else {
            return;
        };
        let artwork_only = cache.artwork.is_some();
        let image = cache.surface.image_snapshot();
        frame.draw_offscreen_layer_to(&image, rect, dst);
        if artwork_only {
            self.paint_retained_pan_chrome(frame, rect);
        }
        self.pan_cache_blits = self.pan_cache_blits.wrapping_add(1);
    }

    /// Blit the resident cache at `offset`. Callers have already
    /// validated the offset via [`Self::pan_cache_offset`].
    pub(in crate::widget_host) fn blit_pan_cache(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        offset: Point2D,
    ) {
        let Some(cache) = self.pan_cache.as_mut() else {
            return;
        };
        let artwork_only = cache.artwork.is_some();
        let image = cache.surface.image_snapshot();
        frame.draw_offscreen_layer(&image, rect, cache.margin, offset);
        if artwork_only {
            self.paint_retained_pan_chrome(frame, rect);
        }
        self.pan_cache_blits = self.pan_cache_blits.wrapping_add(1);
    }

    /// Observability: `(blit_frames, scroll_refreshes, layer_builds)`
    /// counters — the desktop runner's slow-frame log uses the deltas
    /// to attribute a slow frame to blit / scroll / build work.
    pub fn pan_cache_stats(&self) -> (u64, u64, u64) {
        (
            self.pan_cache_blits,
            self.pan_cache_scrolls,
            self.pan_cache_builds,
        )
    }

    /// Observability: whether this frame paints in interactive-degrade
    /// mode (companion to [`Self::pan_cache_stats`] for frame logs).
    pub fn interaction_degrade_active(&self) -> bool {
        self.fast_interaction_active()
    }

    fn paint_retained_pan_chrome(&self, frame: &mut NativeFrameBackend<'_>, rect: Rect) {
        let mut canvas = CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
        canvas.now_ms = self.now_ms;
        canvas.fast_interaction = self.canvas_fast_interaction_active();
        canvas.set_move_layout_stable(self.move_layout_is_stable());
        canvas.set_professional_paint_details(&self.scene_cache);
        canvas.paint_overview_chrome(&mut PaintCx { backend: frame }, rect, None);
    }

    /// Test accessor: number of frames served by a cache blit.
    #[cfg(test)]
    pub(in crate::widget_host) fn pan_cache_blits_for_test(&self) -> u64 {
        self.pan_cache_blits
    }

    /// Test accessor: number of in-place scroll refreshes performed.
    #[cfg(test)]
    pub(in crate::widget_host) fn pan_cache_scrolls_for_test(&self) -> u64 {
        self.pan_cache_scrolls
    }

    /// Test accessor: number of full expanded-layer builds performed.
    #[cfg(test)]
    pub(in crate::widget_host) fn pan_cache_builds_for_test(&self) -> u64 {
        self.pan_cache_builds
    }

    /// Test accessor: whether a cached layer is currently resident.
    #[cfg(test)]
    pub(in crate::widget_host) fn pan_cache_resident_for_test(&self) -> bool {
        self.pan_cache.is_some()
    }

    /// Test accessor: whether the visible region is fully restored.
    #[cfg(test)]
    pub(in crate::widget_host) fn pan_cache_sharp_for_test(&self) -> bool {
        self.pan_cache.as_ref().is_some_and(|cache| cache.sharp)
    }

    /// Test accessor: whether a progressive restore is in flight.
    #[cfg(test)]
    pub(in crate::widget_host) fn pan_cache_restore_active_for_test(&self) -> bool {
        self.pan_cache_restore.is_some()
    }
}

/// Rasterize the ordinary canvas or a clean scene layer. Viewport patches
/// must use the same projection as the seed, keeping chrome entirely live.
pub(super) fn paint_pan_backing(
    canvas: &CanvasViewport<'_>,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    artwork_only: bool,
) {
    if artwork_only {
        canvas.paint_overview_artwork(cx, rect);
    } else {
        canvas.paint(cx, rect);
    }
}

pub(super) fn capture_pan_backing(
    frame: &mut NativeFrameBackend<'_>,
    canvas: &mut CanvasViewport<'_>,
    rect: Rect,
    margin: f32,
    expand: bool,
    seeded_artwork: bool,
) -> (Option<skia_safe::Surface>, Option<Color>) {
    let area = if expand {
        canvas.offset_paint_origin(margin, margin);
        super::paint_pan_cache::expanded_rect(rect, margin)
    } else {
        rect
    };
    let layer = frame.render_offscreen_layer(rect, margin, |off| {
        paint_pan_backing(canvas, &mut PaintCx { backend: off }, area, seeded_artwork);
    });
    if expand && layer.is_none() {
        canvas.offset_paint_origin(-margin, -margin);
    }
    let background = (seeded_artwork && layer.is_some()).then_some(canvas.canvas_background);
    (layer, background)
}

pub(super) fn settled_seed_margin(rect: Rect, dpi: f32) -> Option<f32> {
    if !dpi.is_finite() || dpi <= 0.0 || !rect.size.is_finite() || rect.size.min_element() <= 0.0 {
        return None;
    }
    let pixels = |margin: f32| {
        ((rect.size.x + 2.0 * margin) * dpi).ceil() * ((rect.size.y + 2.0 * margin) * dpi).ceil()
    };
    if pixels(PAN_CACHE_MARGIN) > MAX_SEEDED_PIXELS {
        return None;
    }
    // Solve (w + 2m)(h + 2m) <= limit in logical pixels. The allocator
    // rounds its axes up separately; respect that actual size too.
    let max_logical = MAX_SEEDED_PIXELS / (dpi * dpi);
    let w = rect.size.x;
    let h = rect.size.y;
    let bound = (((w - h).powi(2) + 4.0 * max_logical).sqrt() - w - h) / 4.0;
    let quantized = (bound.min(MAX_SEEDED_MARGIN) * dpi).floor() / dpi;
    let candidate = if pixels(quantized) <= MAX_SEEDED_PIXELS {
        quantized
    } else {
        quantized - 1.0 / dpi
    };
    Some(candidate.max(PAN_CACHE_MARGIN))
}
