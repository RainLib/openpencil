//! Device-aligned moving-layer raster. Large layers retain only the region
//! sampled by the canvas, plus bounded lookahead. All clips stay live.

use super::{aligned_rect, intersection, surface_fits, MAX_TEXTURE_PIXELS};
use crate::NativeFrameBackend;
use op_editor_ui::widgets::PaintCx;
use op_editor_ui::{Point2D, Rect, RenderBackend};

const FIRST_LOOKAHEAD: f32 = 24.0;
const STRIP_LOOKAHEAD: f32 = 96.0;
const IN_PLACE_LOOKAHEAD: f32 = 32.0;
const RESERVATION_LOOKAHEAD: [f32; 3] = [320.0, 160.0, 80.0];
const MAX_WINDOW_PIXELS: f32 = 10_000_000.0;

pub(super) struct MovingRaster {
    extent: Rect,
    dpi: f32,
    whole_fits: bool,
    window_budget: f32,
    resident: Option<Resident>,
}

struct Resident {
    surface: skia_safe::Surface,
    snapshot: Option<skia_safe::Image>,
    /// Allocation and initialized pixels share the same capture grid.
    allocation: Rect,
    coverage: Rect,
}

impl Resident {
    fn image(&mut self) -> &skia_safe::Image {
        self.snapshot
            .get_or_insert_with(|| self.surface.image_snapshot())
    }
}

impl MovingRaster {
    pub(super) fn translated_extent(&self, delta: Point2D) -> Rect {
        Rect {
            origin: self.extent.origin + delta,
            ..self.extent
        }
    }

    pub(super) fn new(extent: Rect, viewport: Rect, dpi: f32, whole_fits: bool) -> Self {
        let device_view = viewport.size * dpi;
        let window_budget =
            (device_view.x * device_view.y * 1.5).clamp(MAX_TEXTURE_PIXELS, MAX_WINDOW_PIXELS);
        Self {
            extent,
            dpi,
            whole_fits,
            window_budget,
            resident: None,
        }
    }

    pub(super) fn idle_window(&self, clip: Rect) -> Option<Rect> {
        self.area(clip, STRIP_LOOKAHEAD)
            .filter(|rect| self.window_fits(*rect))
    }

    pub(super) fn install_prepared_surface(
        &mut self,
        surface: skia_safe::Surface,
        allocation: Rect,
        coverage: Rect,
    ) {
        self.resident = Some(Resident {
            surface,
            snapshot: None,
            allocation,
            coverage,
        });
    }

    /// The clip is the active screen area, and delta is the displacement
    /// from the capture phase. New strips paint into the same device grid,
    /// so existing texels never need to be re-filtered.
    pub(super) fn ensure_visible(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        clip: Rect,
        delta: Point2D,
        mut paint: impl FnMut(&mut PaintCx<'_>, Rect),
    ) -> Option<bool> {
        let source_clip = Rect {
            origin: clip.origin - delta,
            ..clip
        };
        // Linear sampling on a fractional-pixel move can touch one more
        // source pixel beyond the clip. Keep it even without lookahead.
        let Some(needed) = self.area(source_clip, 1.0 / self.dpi) else {
            return Some(false);
        };
        if self
            .resident
            .as_ref()
            .is_some_and(|s| contains(s.coverage, needed))
        {
            return Some(false);
        }
        let lead = if self.resident.is_some() {
            STRIP_LOOKAHEAD
        } else {
            FIRST_LOOKAHEAD
        };
        let wanted = if self.whole_fits {
            self.extent
        } else {
            self.area(source_clip, lead)
                .filter(|r| self.window_fits(*r))
                .unwrap_or(needed)
        };
        // Prefer filling a reserved strip in place over copying a nearly
        // viewport-sized texture. Lookahead alone must not cause a rebase.
        let local_wanted = if self.whole_fits {
            wanted
        } else {
            self.area(source_clip, IN_PLACE_LOOKAHEAD)
                .unwrap_or(needed)
        };
        if let Some(old) = self
            .resident
            .as_mut()
            .filter(|old| contains(old.allocation, needed))
        {
            let local = intersection(local_wanted, old.allocation).unwrap_or(needed);
            let target = union(old.coverage, local);
            old.snapshot = None;
            frame.paint_offscreen_region(&mut old.surface, old.allocation, 0.0, None, |off| {
                for patch in exposed(target, old.coverage) {
                    off.save();
                    off.clip_rect(patch);
                    // A warm backing may have an incomplete next band.
                    // Repaint its uncovered region without doubling alpha.
                    off.clear_offscreen_clip();
                    paint(&mut PaintCx { backend: off }, patch);
                    off.restore();
                }
            });
            old.coverage = target;
            return Some(true);
        }
        // Retain already rendered pixels through a direction reversal,
        // until the union would exceed the fixed per-backing budget.
        let target = self
            .resident
            .as_ref()
            .map(|s| union(s.coverage, wanted))
            .filter(|r| self.window_fits(*r))
            .unwrap_or(wanted);
        if !self.window_fits(target) {
            return None;
        }
        let allocation = self.reservation(target);
        let old = self.resident.as_mut().and_then(|old| {
            let overlap = intersection(old.coverage, target)?;
            Some((old.allocation, old.image(), overlap))
        });
        let mut paint_target = |off: &mut NativeFrameBackend<'_>| {
            off.clip_rect(target);
            if let Some((rect, image, overlap)) = old {
                off.draw_offscreen_layer_to(image, overlap, rect);
                for patch in exposed(target, overlap) {
                    off.save();
                    off.clip_rect(patch);
                    paint(&mut PaintCx { backend: off }, patch);
                    off.restore();
                }
            } else {
                paint(&mut PaintCx { backend: off }, target);
            }
        };
        let (surface, allocation) = frame
            .render_offscreen_layer(allocation, 0.0, &mut paint_target)
            .map(|surface| (surface, allocation))
            .or_else(|| {
                (allocation != target)
                    .then(|| frame.render_offscreen_layer(target, 0.0, &mut paint_target))
                    .flatten()
                    .map(|surface| (surface, target))
            })?;
        self.resident = Some(Resident {
            surface,
            snapshot: None,
            allocation,
            coverage: target,
        });
        Some(true)
    }

    pub(super) fn draw(&mut self, frame: &mut NativeFrameBackend<'_>, clip: Rect, delta: Point2D) {
        if let Some(resident) = self.resident.as_mut() {
            let coverage = Rect {
                origin: resident.coverage.origin + delta,
                ..resident.coverage
            };
            let Some(clip) = (resident.coverage == resident.allocation)
                .then_some(clip)
                .or_else(|| intersection(coverage, clip))
            else {
                return;
            };
            let allocation = resident.allocation;
            frame.draw_offscreen_layer_to(
                resident.image(),
                clip,
                Rect {
                    origin: allocation.origin + delta,
                    ..allocation
                },
            );
        }
    }

    fn area(&self, source_clip: Rect, pad: f32) -> Option<Rect> {
        let inset = Point2D::splat(pad);
        let expanded = aligned_rect(
            Rect {
                origin: source_clip.origin - inset,
                size: source_clip.size + 2.0 * inset,
            },
            self.dpi,
        );
        intersection(expanded, self.extent)
    }

    fn window_fits(&self, rect: Rect) -> bool {
        surface_fits(rect, self.dpi, self.window_budget)
    }

    fn reservation(&self, target: Rect) -> Rect {
        RESERVATION_LOOKAHEAD
            .into_iter()
            .filter_map(|pad| self.area(target, pad))
            .find(|rect| self.window_fits(*rect))
            .unwrap_or(target)
    }
}

fn contains(rect: Rect, sub: Rect) -> bool {
    rect.origin.cmple(sub.origin).all()
        && (rect.origin + rect.size).cmpge(sub.origin + sub.size).all()
}

fn union(a: Rect, b: Rect) -> Rect {
    let origin = a.origin.min(b.origin);
    let end = (a.origin + a.size).max(b.origin + b.size);
    Rect {
        origin,
        size: end - origin,
    }
}

fn exposed(target: Rect, overlap: Rect) -> impl Iterator<Item = Rect> {
    let (x0, y0) = (target.origin.x, target.origin.y);
    let target_end = target.origin + target.size;
    let (x1, y1) = (overlap.origin.x, overlap.origin.y);
    let overlap_end = overlap.origin + overlap.size;
    [
        Rect::xywh(x0, y0, x1 - x0, target.size.y),
        Rect::xywh(
            overlap_end.x,
            y0,
            target_end.x - overlap_end.x,
            target.size.y,
        ),
        Rect::xywh(x1, y0, overlap.size.x, y1 - y0),
        Rect::xywh(
            x1,
            overlap_end.y,
            overlap.size.x,
            target_end.y - overlap_end.y,
        ),
    ]
    .into_iter()
    .filter(|strip| strip.size.min_element() > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NativeBackend;

    #[test]
    fn changing_direction_updates_only_uninitialized_pixels_in_the_reservation() {
        let view = Rect::xywh(0.0, 0.0, 600.0, 380.0);
        let extent = Rect::xywh(-1500.0, -1900.0, 4000.0, 5100.0);
        let mut rast = MovingRaster::new(extent, view, 2.0, false);
        let mut backend = NativeBackend::with_dpi(2.0);
        let mut main = skia_safe::surfaces::raster_n32_premul((1200, 760)).unwrap();
        main.canvas().scale((2.0, 2.0));
        let mut frame = NativeFrameBackend::new(&mut backend, main.canvas());
        frame.with_editor_scene_painters(1.0, |frame| {
            assert_eq!(
                rast.ensure_visible(frame, view, Point2D::ZERO, |_, _| {}),
                Some(true)
            );
            let allocation = rast.resident.as_ref().unwrap().allocation;
            let old = rast.resident.as_ref().unwrap().coverage;
            assert_ne!(allocation, old);
            rast.draw(frame, view, Point2D::ZERO);
            let mut damage = Vec::new();
            let movement = Point2D::new(-31.25, 15.75);
            assert_eq!(
                rast.ensure_visible(frame, view, movement, |_, patch| damage.push(patch)),
                Some(true)
            );
            assert_eq!(rast.resident.as_ref().unwrap().allocation, allocation);
            assert!(!damage.is_empty());
            assert!(damage
                .iter()
                .all(|patch| intersection(*patch, old).is_none()));
            assert!(
                damage.iter().map(|r| r.size.x * r.size.y).sum::<f32>()
                    < view.size.x * view.size.y / 2.0
            );
            rast.draw(frame, view, movement);
            assert_eq!(
                rast.ensure_visible(frame, view, Point2D::ZERO, |_, _| {
                    panic!("direction reversal should reuse the initialized viewport")
                }),
                Some(false)
            );
        });
    }
}
