//! Paint feedback for external MCP writes. Layout, hit testing and document
//! history continue to use the committed nodes, never a preview copy.

use op_editor_core::canvas_write_activity::{CanvasWriteActivity, CursorMode};

use crate::layout_scene::SceneNode;
use crate::{Point2D, Rect};

use super::canvas_agent_cursor::{paint_external_cursor, parse_hex};
use super::canvas_generation_scan::SKELETON_BLUE;
use super::PaintCx;

pub(super) fn paint_cursor(
    cx: &mut PaintCx<'_>,
    activity: &CanvasWriteActivity,
    roots: &[SceneNode],
    origin: Point2D,
    zoom: f32,
    now_ms: u64,
    style: op_editor_core::PencilCursorStyle,
    reduced_motion: bool,
) {
    let Some(cursor) = activity.cursor(now_ms) else {
        return;
    };
    let locate = |id: &str, x_fraction: f32, y_fraction: f32| {
        let node = roots.iter().find_map(|root| root.find(id))?;
        if node.hidden {
            return None;
        }
        let bounds = node.aggregate_bounds();
        Some(Point2D::new(
            origin.x + (bounds.origin.x + bounds.size.x * x_fraction) * zoom,
            origin.y + (bounds.origin.y + bounds.size.y * y_fraction) * zoom,
        ))
    };
    let Some(target) = locate(&cursor.target, 0.42, 0.68) else {
        return;
    };
    let from = cursor
        .from
        .as_deref()
        .and_then(|id| locate(id, 0.42, 0.68))
        .or_else(|| locate(&cursor.target, 0.10, 0.12))
        .unwrap_or(target);
    let t = if reduced_motion {
        1.0
    } else {
        cursor.travel(now_ms)
    };
    let pos = Point2D::new(
        from.x + (target.x - from.x) * t,
        from.y + (target.y - from.y) * t,
    );
    let color = parse_hex(&cursor.color).unwrap_or(SKELETON_BLUE);
    if cursor.mode == CursorMode::Write {
        super::canvas_agent_cursor::paint_named_pen(
            cx,
            pos,
            color,
            &cursor.name,
            style,
            cursor.opacity(now_ms),
        );
    } else {
        paint_external_cursor(cx, pos, color, &cursor.name, cursor.opacity(now_ms));
    }
}

pub(super) fn paint_highlight(cx: &mut PaintCx<'_>, bounds: Rect, progress: Option<f32>) {
    let Some(t) = progress else { return };
    if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
        return;
    }
    let rise = (t * 7.0).clamp(0.0, 1.0);
    let tail = (1.0 - t).sqrt();
    let wave = bounds.size.y * t;
    if wave > 0.0 {
        cx.backend.fill_rect(
            Rect::xywh(bounds.origin.x, bounds.origin.y, bounds.size.x, wave),
            SKELETON_BLUE.with_alpha(0.14 * rise * tail),
        );
    }
    cx.backend
        .stroke_rect(bounds, SKELETON_BLUE.with_alpha(0.74 * rise * tail), 1.0);
}
