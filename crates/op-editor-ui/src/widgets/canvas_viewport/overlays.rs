//! Canvas drop-target preview and the hand-segmented dashed-rect helper
//! used by the viewport overlays.
//!
//! Split out of `canvas_viewport.rs` to keep that spine under the
//! repository's 800-line cap.

use crate::theme::Theme;
use crate::widgets::canvas_viewport_overlay::SELECTION_ACCENT;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect};
use op_editor_core::Viewport as DocViewport;
pub(super) fn paint_drop_indicator(
    cx: &mut PaintCx<'_>,
    canvas_rect: Rect,
    viewport: &DocViewport,
    theme: &Theme,
    indicator: &op_editor_core::editor_ui_state::CanvasDropIndicator,
    paint_ghost: bool,
) {
    let to_screen_rect = |r: op_editor_core::editor_ui_state::CanvasOverlayRect| {
        Rect::xywh(
            canvas_rect.origin.x + viewport.pan_x + r.x as f32 * viewport.zoom,
            canvas_rect.origin.y + viewport.pan_y + r.y as f32 * viewport.zoom,
            r.w as f32 * viewport.zoom,
            r.h as f32 * viewport.zoom,
        )
    };
    let primary = theme.primary;
    if let Some(target) = indicator.target {
        let rect = to_screen_rect(target);
        let outline = Rect::xywh(
            rect.origin.x - 1.5,
            rect.origin.y - 1.5,
            rect.size.x + 3.0,
            rect.size.y + 3.0,
        );
        for (from, to) in rect_edges(outline) {
            cx.backend.stroke_line(from, to, SELECTION_ACCENT, 3.0);
        }
    }
    if paint_ghost {
        let ghost = to_screen_rect(indicator.ghost);
        let ghost_fill = Color { a: 0.10, ..primary };
        let ghost_stroke = Color { a: 0.85, ..primary };
        cx.backend.fill_rect(ghost, ghost_fill);
        paint_dashed_rect(cx, ghost, ghost_stroke, 1.25);
    }
    if let Some(line) = indicator.insertion {
        let from = Point2D::new(
            canvas_rect.origin.x + viewport.pan_x + line.x1 as f32 * viewport.zoom,
            canvas_rect.origin.y + viewport.pan_y + line.y1 as f32 * viewport.zoom,
        );
        let to = Point2D::new(
            canvas_rect.origin.x + viewport.pan_x + line.x2 as f32 * viewport.zoom,
            canvas_rect.origin.y + viewport.pan_y + line.y2 as f32 * viewport.zoom,
        );
        // Span the whole layout, but only issue segments for the visible
        // canvas. Keep the dash phase anchored at the actual frame edge.
        let horizontal = from.y == to.y;
        let (edge, end, clip, length) = if horizontal {
            (from.x, to.x, canvas_rect.origin.x, canvas_rect.size.x)
        } else {
            (from.y, to.y, canvas_rect.origin.y, canvas_rect.size.y)
        };
        let first = edge + ((clip - edge).max(0.0) / 16.0).floor() * 16.0;
        let last = end.min(clip + length);
        if first < last {
            let point = |v| {
                if horizontal {
                    Point2D::new(v, from.y)
                } else {
                    Point2D::new(from.x, v)
                }
            };
            paint_dashed_line(cx, point(first), point(last), SELECTION_ACCENT, 2.0, 8.0);
        }
    }
}

/// Stroke a dashed rectangle as 4 dashed edges (4 px on / 4 px off,
/// screen-space) — the `RenderBackend` trait has no path-effect
/// surface, so the dash is segmented by hand; backend-agnostic.
pub(crate) fn paint_dashed_rect(cx: &mut PaintCx<'_>, rect: Rect, color: Color, width: f32) {
    for (from, to) in rect_edges(rect) {
        paint_dashed_line(cx, from, to, color, width, 4.0);
    }
}

fn rect_edges(rect: Rect) -> [(Point2D, Point2D); 4] {
    let tl = rect.origin;
    let tr = Point2D::new(rect.origin.x + rect.size.x, rect.origin.y);
    let br = Point2D::new(rect.origin.x + rect.size.x, rect.origin.y + rect.size.y);
    let bl = Point2D::new(rect.origin.x, rect.origin.y + rect.size.y);
    [(tl, tr), (tr, br), (br, bl), (bl, tl)]
}

fn paint_dashed_line(
    cx: &mut PaintCx<'_>,
    from: Point2D,
    to: Point2D,
    color: Color,
    width: f32,
    dash: f32,
) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let len = dx.hypot(dy);
    if len <= f32::EPSILON {
        return;
    }
    let at = |t: f32| Point2D::new(from.x + dx * (t / len), from.y + dy * (t / len));
    let mut start = 0.0;
    while start < len {
        cx.backend
            .stroke_line(at(start), at((start + dash).min(len)), color, width);
        start += 2.0 * dash;
    }
}
