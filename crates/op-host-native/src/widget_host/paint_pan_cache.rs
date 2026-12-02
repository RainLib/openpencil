//! Pan-bitmap-cache fast paths for the native paint pass.
//!
//! Split out of `paint.rs` to honour the 800-line cap. These three
//! helpers are the only places allowed to short-circuit the full
//! composition pass: a pure-pan frame blits the resident offscreen
//! layer, a long pan scrolls it in place and repaints only the exposed
//! strips, and the gesture-end restore re-renders one tile per frame
//! until the visible region is sharp again. All three are native-only
//! (the browser has no offscreen GL layer of its own).

use super::canvas_damage_tiles::damage_tiles;
use super::canvas_pan_cache::{paint_pan_backing, CanvasPanCache, PAN_CACHE_MARGIN};
use super::WidgetHostNative;
use crate::backend::NativeFrameBackend;
use op_editor_ui::widgets::{CanvasViewport, PaintCx};
use op_editor_ui::{Point2D, Rect, RenderBackend};

/// The layer-edge strips a shift of `shift` logical px scrolls into
/// view, in the layer's logical space. Shifting content right (`x > 0`)
/// exposes the left edge and vice versa; the vertical strip runs full
/// height and the horizontal strip full width so a diagonal shift's
/// L-shape is fully covered. Each extent is rounded UP to a whole
/// device pixel: the layer copy lands on the pixel grid, so a
/// fractional shift would otherwise leave a one-pixel seam of stale
/// content at the edge.
fn exposed_strips(expanded: Rect, shift: Point2D, dpi: f32) -> Vec<Rect> {
    let extent = |v: f32| (v.abs() * dpi).ceil() / dpi;
    let mut strips = Vec::new();
    let sx = extent(shift.x);
    if sx > 0.0 {
        let x = if shift.x > 0.0 {
            expanded.origin.x
        } else {
            expanded.origin.x + expanded.size.x - sx
        };
        strips.push(Rect {
            origin: Point2D::new(x, expanded.origin.y),
            size: Point2D::new(sx, expanded.size.y),
        });
    }
    let sy = extent(shift.y);
    if sy > 0.0 {
        let y = if shift.y > 0.0 {
            expanded.origin.y
        } else {
            expanded.origin.y + expanded.size.y - sy
        };
        strips.push(Rect {
            origin: Point2D::new(expanded.origin.x, y),
            size: Point2D::new(expanded.size.x, sy),
        });
    }
    strips
}

pub(super) fn expanded_rect(rect: Rect, m: f32) -> Rect {
    Rect::xywh(
        rect.origin.x - m,
        rect.origin.y - m,
        rect.size.x + 2.0 * m,
        rect.size.y + 2.0 * m,
    )
}

fn shifted_coverage(coverage: Rect, offset: Point2D, expanded: Rect) -> Rect {
    let left = (coverage.origin.x + offset.x).max(expanded.origin.x);
    let top = (coverage.origin.y + offset.y).max(expanded.origin.y);
    let right =
        (coverage.origin.x + coverage.size.x + offset.x).min(expanded.origin.x + expanded.size.x);
    let bottom =
        (coverage.origin.y + coverage.size.y + offset.y).min(expanded.origin.y + expanded.size.y);
    Rect::xywh(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

/// Extend a rectangular cache seed only on edges that are about to show.
/// Prefill one modest band so a typical input gesture can blit for several
/// ticks before submitting another strip. Regions do not overlap.
fn coverage_patches(coverage: Rect, wanted: Rect, expanded: Rect, dpi: f32) -> (Rect, Vec<Rect>) {
    const LOOKAHEAD: f32 = 48.0;
    let left = coverage.origin.x;
    let top = coverage.origin.y;
    let right = left + coverage.size.x;
    let bottom = top + coverage.size.y;
    let more = |amount: f32| ((amount + LOOKAHEAD) * dpi).ceil() / dpi;
    let x0 = if wanted.origin.x < left {
        (left - more(left - wanted.origin.x)).max(expanded.origin.x)
    } else {
        left
    };
    let y0 = if wanted.origin.y < top {
        (top - more(top - wanted.origin.y)).max(expanded.origin.y)
    } else {
        top
    };
    let target_right = wanted.origin.x + wanted.size.x;
    let target_bottom = wanted.origin.y + wanted.size.y;
    let x1 = if target_right > right {
        (right + more(target_right - right)).min(expanded.origin.x + expanded.size.x)
    } else {
        right
    };
    let y1 = if target_bottom > bottom {
        (bottom + more(target_bottom - bottom)).min(expanded.origin.y + expanded.size.y)
    } else {
        bottom
    };
    let mut patches = Vec::new();
    if x0 < left {
        patches.push(Rect::xywh(x0, y0, left - x0, y1 - y0));
    }
    if x1 > right {
        patches.push(Rect::xywh(right, y0, x1 - right, y1 - y0));
    }
    if y0 < top {
        patches.push(Rect::xywh(left, y0, right - left, top - y0));
    }
    if y1 > bottom {
        patches.push(Rect::xywh(left, bottom, right - left, y1 - bottom));
    }
    (Rect::xywh(x0, y0, x1 - x0, y1 - y0), patches)
}

impl WidgetHostNative {
    /// Serve the canvas region from the pan bitmap cache: a pure-pan
    /// frame blits the resident layer; past the scroll threshold the
    /// layer first scrolls in place and repaints only the exposed
    /// strips (so a long pan never pays a full re-render hitch).
    /// Returns whether the frame was painted here.
    pub(in crate::widget_host) fn serve_canvas_from_pan_cache(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        canvas_rect: Rect,
    ) -> bool {
        use super::canvas_pan_cache::PAN_CACHE_SCROLL_THRESHOLD;
        if op_editor_ui::widgets::editor_pixel_grid_active(&self.editor_state) {
            self.drop_viewport_pan_cache();
            return false;
        }
        if self
            .pan_cache
            .as_ref()
            .is_some_and(|cache| cache.artwork.is_some())
            && !CanvasViewport::from_editor(&self.editor_state, &self.layout_scene)
                .can_cache_overview_artwork()
        {
            // An effect-driven hover or edit needs the ordinary live painter.
            // The clean artwork is still valid for the next drag press.
            return false;
        }
        if !self.fast_interaction_active() {
            // Gesture over: restore quality progressively (one tile per
            // frame) while the layer keeps blitting, then keep serving
            // the sharp layer until any invalidation. The layer is KEPT
            // across gestures so the next pan skips the expanded rebuild.
            return self.serve_rest_restore(frame, canvas_rect);
        }
        // A live gesture supersedes any in-flight restore.
        self.pan_cache_restore = None;
        if !self.pan_cache_usable() {
            self.drop_viewport_pan_cache();
            return false;
        }
        let dpi = frame.dpi_scale();
        let Some(offset) = self.pan_cache_translation(canvas_rect, dpi) else {
            // Zoom gesture with a retained layer: serve an approximate
            // SCALED blit (soft zoom); the gesture-end repaint restores
            // sharpness. Only zoom gestures take this path — a pan
            // whose cache mismatches must rebuild sharp content.
            if self.last_gesture_was_zoom {
                if let Some(dst) = self.pan_cache_zoom_dst(canvas_rect, dpi) {
                    self.blit_pan_cache_scaled(frame, canvas_rect, dst);
                    return true;
                }
            }
            return false;
        };
        let travelled = offset.abs().max_element();
        let margin = self
            .pan_cache
            .as_ref()
            .map_or(PAN_CACHE_MARGIN, |cache| cache.margin);
        let threshold = if margin > PAN_CACHE_MARGIN {
            // A wide settled seed retains both ends of the gesture. Do
            // not evict those pixels just because a fast tick approached
            // the edge; only rebase when it actually needs more coverage.
            margin
        } else {
            PAN_CACHE_SCROLL_THRESHOLD
        };
        let offset = if travelled > threshold {
            match self.scroll_refresh_pan_cache(frame, canvas_rect, dpi, travelled > margin) {
                Some(residual) => residual,
                None => return false,
            }
        } else {
            offset
        };
        if self
            .pan_cache
            .as_ref()
            .is_some_and(|cache| cache.coverage.is_some())
        {
            let mut cache = self.pan_cache.take().expect("seed cache available");
            self.extend_pan_seed(frame, &mut cache, canvas_rect, offset, dpi);
            self.pan_cache = Some(cache);
        }
        self.blit_pan_cache(frame, canvas_rect, offset);
        true
    }

    fn extend_pan_seed(
        &self,
        frame: &mut NativeFrameBackend<'_>,
        cache: &mut CanvasPanCache,
        canvas_rect: Rect,
        residual: Point2D,
        dpi: f32,
    ) {
        let Some(coverage) = cache.coverage else {
            return;
        };
        let m = cache.margin;
        let expanded = expanded_rect(canvas_rect, m);
        let wanted = Rect {
            origin: canvas_rect.origin - residual,
            size: canvas_rect.size,
        };
        let (next, patches) = coverage_patches(coverage, wanted, expanded, dpi);
        if patches.is_empty() {
            return;
        }
        let mut canvas = CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
        canvas.set_professional_paint_details(&self.scene_cache);
        canvas.now_ms = self.now_ms;
        canvas.fast_interaction = true;
        canvas.offset_paint_origin(m - residual.x, m - residual.y);
        for strip in patches {
            canvas.cull_override = Some(strip);
            frame.paint_offscreen_region(&mut cache.surface, canvas_rect, m, Some(strip), |off| {
                let mut cx = PaintCx { backend: off };
                paint_pan_backing(&canvas, &mut cx, expanded, cache.artwork.is_some());
            });
        }
        cache.coverage = (next != expanded).then_some(next);
        cache.sharp = false;
    }

    /// Scroll the cached layer by the whole-device-pixel part of the
    /// accumulated pan and repaint ONLY the strips scrolling exposed
    /// (nodes culled to each strip — a fraction of a full frame).
    /// Returns the residual sub-pixel blit offset.
    fn scroll_refresh_pan_cache(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        canvas_rect: Rect,
        dpi: f32,
        beyond_margin: bool,
    ) -> Option<Point2D> {
        use op_editor_ui::widgets::browser_canvas::intersection;
        let cache = self.pan_cache.as_ref()?;
        let m = cache.margin;
        let snap = |v: f32| (v * dpi).round() / dpi;
        let dx = self.editor_state.viewport.pan_x - cache.pan.x;
        let dy = self.editor_state.viewport.pan_y - cache.pan.y;
        // Refresh only the DOMINANT axis: one strip = one scene
        // traversal + one render-target pass per refresh. A diagonal
        // fling whose minor axis also crosses the threshold simply
        // refreshes it on the next frame — same total work, half the
        // single-frame budget.
        let (sdx, sdy) = if beyond_margin {
            (snap(dx), snap(dy))
        } else if dx.abs() >= dy.abs() {
            (snap(dx), 0.0)
        } else {
            (0.0, snap(dy))
        };
        let expanded = expanded_rect(canvas_rect, m);
        let shift = Point2D::new(sdx, sdy);
        let residual = Point2D::new(dx - sdx, dy - sdy);
        let overflow_coverage = if beyond_margin {
            // An OS-coalesced pointer sample can outrun the entire guard
            // band while most of the preceding viewport is still visible.
            // Keep that overlap and let extend_pan_seed fill visible gaps.
            let coverage = shifted_coverage(cache.coverage.unwrap_or(expanded), shift, expanded);
            let wanted = Rect {
                origin: canvas_rect.origin - residual,
                size: canvas_rect.size,
            };
            intersection(coverage, wanted)?;
            Some(coverage)
        } else {
            None
        };
        let mut cache = self.pan_cache.take()?;
        // 1. Shift the surviving pixels by a whole device-pixel delta —
        //    a lossless copy, so repeated refreshes never accumulate
        //    resampling blur.
        let snapshot = cache.surface.image_snapshot();
        {
            let offscreen = cache.surface.canvas();
            let save = offscreen.save();
            offscreen.reset_matrix();
            let mut paint = skia_safe::Paint::default();
            paint.set_blend_mode(skia_safe::BlendMode::Src);
            offscreen.draw_image(&snapshot, (sdx * dpi, sdy * dpi), Some(&paint));
            offscreen.restore_to_count(save);
        }
        cache.pan = Point2D::new(cache.pan.x + sdx, cache.pan.y + sdy);
        // The layer stays anchored at `cache.pan`, which the snap and
        // the dominant-axis-only refresh leave BEHIND the live viewport
        // pan: sub-device-pixel on the refreshed axis, but the whole
        // untouched delta on the other one. The blit below translates
        // the entire layer by that residual, so strips must be painted
        // as if the pan were `cache.pan` — painting them at the live
        // pan lands them at twice the residual, a mis-registered band
        // up to the full margin wide on a diagonal gesture.
        // 2. Repaint only the exposed strips. Shifting content right
        //    (sdx > 0) exposes the left edge, and vice versa; the
        //    vertical strip runs full height and the horizontal strip
        //    full width so a diagonal pan's L-shape is fully covered.
        let strips = if let Some(coverage) = overflow_coverage {
            cache.coverage = Some(coverage);
            Vec::new()
        } else if let Some(coverage) = cache.coverage {
            cache.coverage = Some(shifted_coverage(coverage, shift, expanded));
            // The caller fills any gap the new camera can actually see.
            Vec::new()
        } else {
            exposed_strips(expanded, shift, dpi)
        };
        if !strips.is_empty() {
            let mut canvas = CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
            canvas.set_professional_paint_details(&self.scene_cache);
            canvas.now_ms = self.now_ms;
            canvas.fast_interaction = true;
            canvas.offset_paint_origin(m - residual.x, m - residual.y);
            for strip in strips {
                canvas.cull_override = Some(strip);
                frame.paint_offscreen_region(
                    &mut cache.surface,
                    canvas_rect,
                    m,
                    Some(strip),
                    |off| {
                        let mut cx = PaintCx { backend: off };
                        paint_pan_backing(&canvas, &mut cx, expanded, cache.artwork.is_some());
                    },
                );
            }
        }
        self.pan_cache_scrolls = self.pan_cache_scrolls.wrapping_add(1);
        // Strips paint in degrade mode — the layer needs a fresh
        // progressive restore once the gesture ends.
        cache.sharp = false;
        self.pan_cache = Some(cache);
        Some(residual)
    }

    /// Rest-time serve: progressively restore the visible region to
    /// full quality (one tile per frame) into the retained layer, then
    /// keep blitting the sharp layer until any invalidation. Returns
    /// whether this frame was painted here.
    fn serve_rest_restore(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        canvas_rect: Rect,
    ) -> bool {
        use super::canvas_pan_cache::PAN_CACHE_RESTORE_TILES;
        // Rest blits must never freeze time-driven canvas visuals.
        let rest_usable = self.pan_cache_content_static();
        if !rest_usable {
            self.drop_viewport_pan_cache();
            return false;
        }
        let dpi = frame.dpi_scale();
        let raster_generation = frame.raster_generation();
        let ui = &self.editor_state.editor_ui;
        let hovered_now = ui
            .chat_team_result_hover
            .as_ref()
            .or(ui.canvas_hover_node.as_ref())
            .cloned();
        {
            let Some(cache) = self.pan_cache.as_ref() else {
                self.pan_cache_restore = None;
                return false;
            };
            // Hover is baked into the layer, and some hover clears skip
            // `mark_dirty` — a stamp mismatch must repaint direct.
            if cache.artwork.is_none() && cache.hovered != hovered_now {
                self.drop_viewport_pan_cache();
                return false;
            }
        }
        // Image decodes land on a worker after the frame that queued
        // them and touch no editor state, so no `mark_dirty` fires: a
        // sharp layer would keep serving the blur-up placeholder until
        // something unrelated invalidated it. Restart the progressive
        // restore instead of dropping the layer, so the fix costs a few
        // rest frames rather than a full rebuild — and costs a live
        // gesture nothing at all, which is the point of the cache.
        if let Some(cache) = self.pan_cache.as_mut() {
            if cache.raster_generation != raster_generation {
                cache.raster_generation = raster_generation;
                cache.sharp = false;
                self.pan_cache_restore = None;
            }
        }
        let Some(offset) = self.pan_cache_offset(canvas_rect, dpi) else {
            self.pan_cache_restore = None;
            return false;
        };
        if offset != Point2D::new(0.0, 0.0)
            && self
                .pan_cache
                .as_ref()
                .is_some_and(|cache| cache.coverage.is_some())
        {
            let mut cache = self.pan_cache.take().expect("seed cache available");
            self.extend_pan_seed(frame, &mut cache, canvas_rect, offset, dpi);
            self.pan_cache = Some(cache);
        }
        if self.pan_cache.as_ref().is_some_and(|cache| cache.sharp)
            && self.pan_cache_restore.is_none()
        {
            self.blit_pan_cache(frame, canvas_rect, offset);
            return true;
        }
        // Start the restore: rebase the layer onto the exact current
        // pan (one resampled shift of the degraded content) so tiles
        // repaint at identity alignment and the final blit is 1:1.
        if self.pan_cache_restore.is_none() {
            if offset.x != 0.0 || offset.y != 0.0 {
                if let Some(cache) = self.pan_cache.as_mut() {
                    let snapshot = cache.surface.image_snapshot();
                    let offscreen = cache.surface.canvas();
                    let save = offscreen.save();
                    offscreen.reset_matrix();
                    let mut paint = skia_safe::Paint::default();
                    paint.set_blend_mode(skia_safe::BlendMode::Src);
                    offscreen.draw_image(&snapshot, (offset.x * dpi, offset.y * dpi), Some(&paint));
                    offscreen.restore_to_count(save);
                    cache.pan = Point2D::new(
                        self.editor_state.viewport.pan_x,
                        self.editor_state.viewport.pan_y,
                    );
                    if let Some(coverage) = cache.coverage {
                        cache.coverage = Some(shifted_coverage(
                            coverage,
                            offset,
                            expanded_rect(canvas_rect, cache.margin),
                        ));
                    }
                }
            }
            let device = canvas_rect.size * dpi;
            let dense = device.x * device.y >= 4_000_000.0 && self.pan_scene_worth_caching();
            let mut tiles = if dense {
                // On a large Retina window a full-width strip can still
                // redraw several imported boards in a single frame.
                damage_tiles(canvas_rect, dpi, std::iter::once(canvas_rect))
            } else {
                let tile_h = (canvas_rect.size.y / PAN_CACHE_RESTORE_TILES as f32).ceil();
                (0..PAN_CACHE_RESTORE_TILES)
                    .map(|i| Rect {
                        origin: Point2D::new(
                            canvas_rect.origin.x,
                            canvas_rect.origin.y + i as f32 * tile_h,
                        ),
                        size: Point2D::new(canvas_rect.size.x, tile_h),
                    })
                    .collect()
            };
            // The rebase shift vacates a strip at the layer edge that
            // the visible-region tiles never reach. It sits in the
            // margin, so nothing shows until the NEXT gesture scrolls
            // it back on screen — as a band still registered to the
            // pre-rebase anchor. Restoring it as a trailing tile keeps
            // the whole layer, margin included, one coherent image.
            if let Some(cache) = self
                .pan_cache
                .as_ref()
                .filter(|cache| cache.coverage.is_none())
            {
                let expanded = expanded_rect(canvas_rect, cache.margin);
                let strips = exposed_strips(expanded, offset, dpi);
                if dense {
                    tiles.extend(damage_tiles(expanded, dpi, strips.into_iter()));
                } else {
                    tiles.extend(strips);
                }
            }
            self.pan_cache_restore =
                Some(super::canvas_pan_cache::PanCacheRestore { tiles, next: 0 });
        }
        // Repaint the next tile at FULL quality into the layer.
        if let Some(restore) = self.pan_cache_restore.take() {
            let mut restore = restore;
            if let (Some(tile), Some(mut cache)) = (
                restore.tiles.get(restore.next).copied(),
                self.pan_cache.take(),
            ) {
                let m = cache.margin;
                let expanded = expanded_rect(canvas_rect, m);
                {
                    let mut canvas =
                        CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
                    canvas.set_professional_paint_details(&self.scene_cache);
                    canvas.now_ms = self.now_ms;
                    canvas.fast_interaction = false;
                    canvas.offset_paint_origin(m, m);
                    canvas.cull_override = Some(tile);
                    frame.paint_offscreen_region(
                        &mut cache.surface,
                        canvas_rect,
                        m,
                        Some(tile),
                        |off| {
                            let mut cx = PaintCx { backend: off };
                            paint_pan_backing(&canvas, &mut cx, expanded, cache.artwork.is_some());
                        },
                    );
                }
                restore.next += 1;
                if restore.next >= restore.tiles.len() {
                    cache.sharp = true;
                    self.pan_cache = Some(cache);
                } else {
                    self.pan_cache = Some(cache);
                    self.pan_cache_restore = Some(restore);
                }
            }
        }
        self.blit_pan_cache(frame, canvas_rect, Point2D::new(0.0, 0.0));
        true
    }
}
