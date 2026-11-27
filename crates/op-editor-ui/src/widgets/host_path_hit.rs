//! Path controls use the same stage transform as the canvas.

use super::canvas_region;
use crate::{layout_scene::LayoutScene, Point2D, Rect};
use op_editor_core::{host_drag_state::AnchorDragTarget, EditorState};

/// 8 screen-px grab radius (TS `PATH_CONTROL_HIT_RADIUS`), squared and
/// expressed in doc space so the comparison stays multiplication-only.
fn grab_radius_sq(zoom: f32) -> f32 {
    64.0 / (zoom * zoom)
}

/// Hit-test the selected Path node's anchors / bezier handles at screen
/// point `(x, y)`. Returns `(node id, anchor index, what was grabbed)`.
///
/// Handles hit-test before anchors — TS `hitTestPathControl` walks
/// handleOut → handleIn across all anchors first
/// (`skia-hit-handlers.ts:136-159`). Ghost (unset) handles are grabbable
/// only with the Pen tool; the Select-tool editor shows existing handles
/// only (TS overlay parity).
pub fn path_anchor_hit(
    state: &EditorState,
    scene: &LayoutScene,
    x: f32,
    y: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<(String, usize, AnchorDragTarget)> {
    use crate::layout_scene::NodeKind;
    use crate::widgets::path_handle_positions;
    use op_editor_core::pen::PathHandleSide;

    if !matches!(
        state.tool,
        op_editor_core::Tool::Pen | op_editor_core::Tool::Select
    ) {
        return None;
    }
    if state.selection_count() != 1 {
        return None;
    }
    let sel = state.selection.anchor.as_str().to_string();
    let node = scene.active_page()?.find(&sel)?;
    if !matches!(node.kind, NodeKind::Path) {
        return None;
    }
    let (cx0, cy0, _cw, _ch) = canvas_region(state, viewport_w, viewport_h);
    let zoom = state.viewport.zoom.max(0.0001);
    let canvas_local = Point2D::new(x - cx0, y - cy0);
    let mut doc = state.viewport.to_document(canvas_local);
    // Un-rotate the cursor into the node's local frame — handle
    // positions are stored unrotated but the path paints rotated.
    if node.rotation.abs() > f32::EPSILON {
        let b: Rect = node.aggregate_bounds();
        let centre = Point2D::new(b.origin.x + b.size.x / 2.0, b.origin.y + b.size.y / 2.0);
        doc = crate::widgets::rotate_point(doc, centre, -node.rotation);
    }
    let r2 = grab_radius_sq(zoom);
    let hit = |p: Point2D| (doc.x - p.x).powi(2) + (doc.y - p.y).powi(2) <= r2;
    let pen_tool = matches!(state.tool, op_editor_core::Tool::Pen);
    for (i, a) in node.path_anchors.iter().enumerate() {
        let (hin, hout) = path_handle_positions(a, zoom);
        if (a.handle_out.is_some() || pen_tool) && hit(hout) {
            return Some((
                sel.clone(),
                i,
                AnchorDragTarget::Handle(PathHandleSide::Out),
            ));
        }
        if (a.handle_in.is_some() || pen_tool) && hit(hin) {
            return Some((sel.clone(), i, AnchorDragTarget::Handle(PathHandleSide::In)));
        }
    }
    for (i, a) in node.path_anchors.iter().enumerate() {
        if hit(a.pos) {
            return Some((sel.clone(), i, AnchorDragTarget::Anchor));
        }
    }
    // Paths without resolved anchor data fall back to `points`.
    if node.path_anchors.is_empty() {
        for (i, p) in node.points.iter().enumerate() {
            if hit(*p) {
                return Some((sel.clone(), i, AnchorDragTarget::Anchor));
            }
        }
    }
    None
}
