//! Align / distribute mutators — ported from shell-core's
//! `document/align.rs`, retargeted onto `EditorState` +
//! `jian_ops_schema::PenNode`.
//!
//! Reference frame:
//!   - 2+ selected → union of the selection's aggregate bounds.
//!   - 1 selected → parent container's aggregate bounds (a top-level
//!     node has no useful reference and silently no-ops).
//!
//! Distribute requires 3+ nodes; fewer silently no-ops.
//!
//! All deltas go through [`crate::walkers::translate_subtree`]: only
//! the moved node's own origin shifts, and its descendants ride along
//! because child coords are parent-relative — exactly like drag-move.
//! An ancestor-already-in-set dedup stops a descendant moving twice.

use crate::geometry::{aggregate_bounds, union_aggregate_bounds, union_of, DocRect};
use crate::node_id::NodeId;
use crate::pen_node_ext::PenNodeExt;
use crate::state::EditorState;
use crate::walkers::{find_node, is_ancestor_in_set, translate_subtree};
use jian_ops_schema::node::PenNode;

/// The six align edges + two distribute axes the PropertyPanel's
/// Align section exposes. Ported verbatim from shell-core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignAction {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
    DistributeH,
    DistributeV,
}

impl AlignAction {
    fn is_distribute(self) -> bool {
        matches!(self, Self::DistributeH | Self::DistributeV)
    }
    fn is_horizontal(self) -> bool {
        matches!(
            self,
            Self::Left | Self::CenterH | Self::Right | Self::DistributeH
        )
    }
}

impl EditorState {
    /// Align the active editable roots using the editor's live layout boxes.
    /// Each box and ID must match the full selection in order. Validate the
    /// whole batch first so an unmeasured or ineligible root never partially
    /// moves the selection. Automatic dimensions remain authored as-is.
    pub fn align_selected_root_layout(
        &mut self,
        action: AlignAction,
        boxes: Vec<(NodeId, DocRect)>,
    ) -> bool {
        let minimum = if action.is_distribute() { 3 } else { 2 };
        if boxes.len() < minimum
            || boxes.len() != self.selection.len()
            || !boxes
                .iter()
                .zip(&self.selection.set)
                .all(|((id, rect), selected)| {
                    id == selected
                        && self.is_editable(id)
                        && self
                            .active_children()
                            .iter()
                            .any(|n| n.id_str() == id.as_str())
                        && rect.w > 0.0
                        && rect.h > 0.0
                        && [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h]
                            .into_iter()
                            .all(f64::is_finite)
                })
        {
            return false;
        }
        let pre = self.snapshot_for_history();
        let children = self.active_children_mut();
        let moved = if action.is_distribute() {
            distribute_boxes(children, boxes, action, true)
        } else {
            let reference = union_of(boxes.iter().map(|(_, rect)| *rect));
            let mut moved = false;
            for (id, rect) in boxes {
                let (dx, dy) = align_delta(rect, reference, action);
                // The live scene is f32. A repeated step at an apparent
                // tie must not create a tiny edit or a second undo item.
                if dx.abs().max(dy.abs()) <= 1e-4 {
                    continue;
                }
                moved |= translate_layout_root(children, &id, dx, dy);
            }
            moved
        };
        if moved {
            self.history_push_past(pre);
        }
        moved
    }

    /// Apply alignment or distribution to the active selection.
    /// Returns true when at least one node moved; pushes history
    /// only on real motion.
    pub fn align_selected(&mut self, action: AlignAction) -> bool {
        let editable: Vec<NodeId> = self
            .selection
            .set
            .iter()
            .filter(|id| self.is_editable(id))
            .cloned()
            .collect();
        if editable.is_empty() {
            return false;
        }
        if action.is_distribute() && editable.len() < 3 {
            return false;
        }
        // Resolve the reference rect against an immutable borrow
        // before taking the mutable one.
        let reference = {
            let children = self.active_children();
            if editable.len() >= 2 {
                match union_aggregate_bounds(children, &editable) {
                    Some(r) => r,
                    None => return false,
                }
            } else {
                match parent_aggregate_bounds(children, &editable[0]) {
                    Some(r) => r,
                    None => return false,
                }
            }
        };
        let pre = self.snapshot_for_history();
        let children = self.active_children_mut();
        let moved = if action.is_distribute() {
            apply_distribute(children, &editable, action)
        } else {
            apply_align(children, &editable, reference, action)
        };
        if moved {
            self.history_push_past(pre);
        }
        moved
    }
}

/// Move each editable node so its edge / center matches `reference`.
///
/// Ancestor-in-set dedup: when both an ancestor and a descendant are
/// selected, only the ancestor moves — the descendant rides along
/// (its coords are parent-relative).
fn apply_align(
    children: &mut [PenNode],
    editable: &[NodeId],
    reference: DocRect,
    action: AlignAction,
) -> bool {
    let mut moved = false;
    for id in editable {
        if is_ancestor_in_set(children, id, editable) {
            continue;
        }
        // Engine-positioned flex children can't move independently; a
        // translate would materialize x/y and detach them from flow.
        if crate::walkers::is_flow_child_of_flex(children, id) {
            continue;
        }
        let Some(cur) = find_node(children, id).map(aggregate_bounds) else {
            continue;
        };
        let (dx, dy) = align_delta(cur, reference, action);
        if dx == 0.0 && dy == 0.0 {
            continue;
        }
        if let Some(node) = crate::walkers::find_node_mut(children, id) {
            translate_subtree(node, dx, dy);
            moved = true;
        }
    }
    moved
}

fn align_delta(cur: DocRect, reference: DocRect, action: AlignAction) -> (f64, f64) {
    match action {
        AlignAction::Left => (reference.x - cur.x, 0.0),
        AlignAction::Right => ((reference.x + reference.w) - (cur.x + cur.w), 0.0),
        AlignAction::CenterH => (
            (reference.x + reference.w / 2.0) - (cur.x + cur.w / 2.0),
            0.0,
        ),
        AlignAction::Top => (0.0, reference.y - cur.y),
        AlignAction::Bottom => (0.0, (reference.y + reference.h) - (cur.y + cur.h)),
        AlignAction::CenterV => (
            0.0,
            (reference.y + reference.h / 2.0) - (cur.y + cur.h / 2.0),
        ),
        AlignAction::DistributeH | AlignAction::DistributeV => unreachable!(),
    }
}

fn translate_layout_root(children: &mut [PenNode], id: &NodeId, dx: f64, dy: f64) -> bool {
    // Do not traverse mutable child vectors for a known root. Doing so
    // materializes empty children on earlier, unrelated container nodes.
    let Some(node) = children.iter_mut().find(|n| n.id_str() == id.as_str()) else {
        return false;
    };
    let base = node.base_mut();
    if dx != 0.0 {
        base.x = Some(base.x.unwrap_or(0.0) + dx);
    }
    if dy != 0.0 {
        base.y = Some(base.y.unwrap_or(0.0) + dy);
    }
    true
}

/// Sort by center along the distribution axis, then evenly space the
/// inner nodes between the outermost two. Endpoints stay put.
fn apply_distribute(children: &mut [PenNode], editable: &[NodeId], action: AlignAction) -> bool {
    // Ancestor-in-set dedup before sorting — a selected ancestor +
    // descendant must not contribute two anchors.
    let filtered: Vec<NodeId> = editable
        .iter()
        .filter(|id| !is_ancestor_in_set(children, id, editable))
        // Engine-positioned flex children are excluded from distribution
        // for the same reason as the align/translate paths.
        .filter(|id| !crate::walkers::is_flow_child_of_flex(children, id))
        .cloned()
        .collect();
    let boxes = filtered
        .iter()
        .filter_map(|id| find_node(children, id).map(|n| (id.clone(), aggregate_bounds(n))))
        .collect();
    distribute_boxes(children, boxes, action, false)
}

fn distribute_boxes(
    children: &mut [PenNode],
    mut sorted: Vec<(NodeId, DocRect)>,
    action: AlignAction,
    roots_only: bool,
) -> bool {
    if sorted.len() < 3 {
        return false;
    }
    let horizontal = action.is_horizontal();
    let roundoff = if roots_only { 1e-4 } else { 0.0 };
    let center = |r: &DocRect| -> f64 {
        if horizontal {
            r.x + r.w / 2.0
        } else {
            r.y + r.h / 2.0
        }
    };
    sorted.sort_by(|a, b| {
        center(&a.1)
            .partial_cmp(&center(&b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let n = sorted.len();
    let first_c = center(&sorted[0].1);
    let last_c = center(&sorted[n - 1].1);
    let step = (last_c - first_c) / (n - 1) as f64;
    let mut moved = false;
    for (i, entry) in sorted.iter().enumerate().take(n - 1).skip(1) {
        let (id, cur) = (entry.0.clone(), entry.1);
        let cur_c = center(&cur);
        let target_c = first_c + step * i as f64;
        let delta = target_c - cur_c;
        if delta.abs() <= roundoff {
            continue;
        }
        let (dx, dy) = if horizontal {
            (delta, 0.0)
        } else {
            (0.0, delta)
        };
        if roots_only {
            moved |= translate_layout_root(children, &id, dx, dy);
        } else if let Some(node) = crate::walkers::find_node_mut(children, &id) {
            translate_subtree(node, dx, dy);
            moved = true;
        }
    }
    moved
}

/// Walk `children` for the node whose own `children` vec holds
/// `target`, returning that parent's aggregate bounds in the child's
/// local coordinate space. Each authored parent dimension spans
/// `0..size`; a missing dimension derives that axis from the
/// parent-relative child union. `None` when `target` is top-level or
/// absent.
fn parent_aggregate_bounds(children: &[PenNode], target: &NodeId) -> Option<DocRect> {
    for child in children {
        if let Some(grand) = child.children() {
            if grand.iter().any(|c| c.id_str() == target.as_str()) {
                let derived = union_of(grand.iter().map(aggregate_bounds));
                let width = child.width_px();
                let height = child.height_px();
                return Some(DocRect {
                    x: if width.is_some() { 0.0 } else { derived.x },
                    y: if height.is_some() { 0.0 } else { derived.y },
                    w: width.unwrap_or(derived.w),
                    h: height.unwrap_or(derived.h),
                });
            }
            if let Some(rect) = parent_aggregate_bounds(grand, target) {
                return Some(rect);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::aggregate_bounds;
    use crate::test_support::{frame, rect, state_with};
    use crate::walkers::find_node;

    /// A state with `n` rectangles at known offsets, all selected.
    fn rects(positions: &[(f64, f64, f64, f64)]) -> EditorState {
        let roots: Vec<PenNode> = positions
            .iter()
            .enumerate()
            .map(|(i, &(x, y, w, h))| rect(&format!("n{}", 10 + i), "r", x, y, w, h))
            .collect();
        let mut s = state_with(roots);
        let ids: Vec<NodeId> = positions
            .iter()
            .enumerate()
            .map(|(i, _)| NodeId::new(format!("n{}", 10 + i)))
            .collect();
        s.selection.anchor = ids.last().cloned().unwrap();
        s.selection.set = ids;
        s
    }

    fn bx(s: &EditorState, id: &str) -> DocRect {
        aggregate_bounds(find_node(s.active_children(), &NodeId::new(id)).unwrap())
    }

    fn child_in_offset_parent_frame() -> EditorState {
        let child = rect("n20", "c", 15.0, 25.0, 40.0, 30.0);
        let parent = frame("n10", "f", 320.0, 240.0, 200.0, 120.0, vec![child]);
        let mut state = state_with(vec![parent]);
        state.set_single_selection(NodeId::new("n20"));
        state
    }

    fn authored_local_position(state: &EditorState, id: &str) -> (f64, f64) {
        let base = find_node(state.active_children(), &NodeId::new(id))
            .unwrap()
            .base();
        (base.x.unwrap(), base.y.unwrap())
    }

    #[test]
    fn root_layout_alignment_uses_the_live_extent_and_does_not_freeze_automatic_text() {
        let text: PenNode = serde_json::from_value(serde_json::json!({
            "type": "text", "id": "t", "x": 23, "y": -76,
            "textGrowth": "auto", "fontSize": 16, "content": "Alignment",
        }))
        .unwrap();
        let mut state = state_with(vec![
            rect("r", "Rectangle", -117.0, -216.0, 107.0, 62.0),
            text,
        ]);
        state.set_single_selection(NodeId::new("r"));
        state.toggle_selection(NodeId::new("t"));
        let original = state.doc.clone();
        let mut geometry = vec![
            (
                NodeId::new("r"),
                DocRect {
                    x: -117.0,
                    y: -216.0,
                    w: 107.0,
                    h: 62.0,
                },
            ),
            (
                NodeId::new("t"),
                DocRect {
                    x: 23.0,
                    y: -76.0,
                    w: 138.0,
                    h: 22.0,
                },
            ),
        ];
        assert!(state.align_selected_root_layout(AlignAction::Right, geometry.clone()));
        assert_eq!(authored_local_position(&state, "r"), (54.0, -216.0));
        assert_eq!(state.active_children()[1], original.children[1]);
        geometry[0].1.x = 54.0;
        assert!(!state.align_selected_root_layout(AlignAction::Right, geometry));
        assert_eq!(state.history.past.len(), 1);
        assert!(state.undo());
        assert_eq!(state.doc, original);
    }

    #[test]
    fn root_layout_alignment_rejects_a_stale_or_incomplete_box_batch_atomically() {
        let mut state = rects(&[(0.0, 0.0, 40.0, 20.0), (50.0, 100.0, 30.0, 20.0)]);
        let original = state.doc.clone();
        let mut batch: Vec<_> = state
            .selection
            .set
            .iter()
            .map(|id| (id.clone(), bx(&state, id.as_str())))
            .collect();
        batch[1].1.h = f64::NAN;
        assert!(!state.align_selected_root_layout(AlignAction::Bottom, batch.clone()));
        batch[1].1.h = 20.0;
        batch.swap(0, 1);
        assert!(!state.align_selected_root_layout(AlignAction::Bottom, batch));
        assert_eq!(state.doc, original);
        assert!(state.history.past.is_empty());
    }

    #[test]
    fn root_layout_distribution_edits_only_the_middle_coordinate() {
        let nodes: Vec<PenNode> = serde_json::from_value(serde_json::json!([
            {"type":"rectangle", "id":"r", "x":0, "y":0, "width":40, "height":20},
            {"type":"text", "id":"t", "y":35, "textGrowth":"auto", "fontSize":16, "content":"Live"},
            {"type":"rectangle", "id":"u", "x":60, "y":100, "width":40, "height":20}
        ]))
        .unwrap();
        let mut state = state_with(nodes);
        state.set_single_selection(NodeId::new("r"));
        state.toggle_selection(NodeId::new("t"));
        state.toggle_selection(NodeId::new("u"));
        let boxes = state
            .selection
            .set
            .iter()
            .map(|id| {
                let bounds = if id.as_str() == "t" {
                    DocRect {
                        x: 0.0,
                        y: 35.0,
                        w: 60.0,
                        h: 30.0,
                    }
                } else {
                    bx(&state, id.as_str())
                };
                (id.clone(), bounds)
            })
            .collect();
        let before = state.doc.clone();
        let mut expected = before.clone();
        expected.children[1].base_mut().y = Some(45.0);
        assert!(state.align_selected_root_layout(AlignAction::DistributeV, boxes));
        assert_eq!(state.doc, expected);
        assert_eq!(state.history.past.len(), 1);
        assert!(state.undo());
        assert_eq!(state.doc, before);
    }

    #[test]
    fn align_left_snaps_to_union_min_x() {
        let mut s = rects(&[(10.0, 0.0, 40.0, 20.0), (50.0, 100.0, 30.0, 20.0)]);
        assert!(s.align_selected(AlignAction::Left));
        assert_eq!(bx(&s, "n10").x, 10.0);
        assert_eq!(bx(&s, "n11").x, 10.0);
        assert_eq!(s.history.past.len(), 1);
    }

    #[test]
    fn align_right_snaps_to_union_max_x() {
        let mut s = rects(&[(0.0, 0.0, 40.0, 20.0), (50.0, 100.0, 30.0, 20.0)]);
        assert!(s.align_selected(AlignAction::Right));
        // Union max-x = 80; first node right=80 → x=40.
        assert_eq!(bx(&s, "n10").x, 40.0);
        assert_eq!(bx(&s, "n11").x, 50.0);
    }

    #[test]
    fn align_center_h_snaps_to_union_mid_x() {
        let mut s = rects(&[(0.0, 0.0, 40.0, 20.0), (60.0, 100.0, 20.0, 20.0)]);
        assert!(s.align_selected(AlignAction::CenterH));
        assert_eq!(bx(&s, "n10").x, 20.0);
        assert_eq!(bx(&s, "n11").x, 30.0);
    }

    #[test]
    fn align_top_snaps_to_union_min_y() {
        let mut s = rects(&[(0.0, 10.0, 20.0, 20.0), (50.0, 80.0, 20.0, 20.0)]);
        assert!(s.align_selected(AlignAction::Top));
        assert_eq!(bx(&s, "n10").y, 10.0);
        assert_eq!(bx(&s, "n11").y, 10.0);
    }

    #[test]
    fn align_bottom_snaps_to_union_max_y() {
        let mut s = rects(&[(0.0, 0.0, 20.0, 20.0), (50.0, 50.0, 20.0, 30.0)]);
        assert!(s.align_selected(AlignAction::Bottom));
        assert_eq!(bx(&s, "n10").y, 60.0);
        assert_eq!(bx(&s, "n11").y, 50.0);
    }

    #[test]
    fn align_center_v_snaps_to_union_mid_y() {
        let mut s = rects(&[(0.0, 0.0, 20.0, 40.0), (50.0, 60.0, 20.0, 20.0)]);
        assert!(s.align_selected(AlignAction::CenterV));
        assert_eq!(bx(&s, "n10").y, 20.0);
        assert_eq!(bx(&s, "n11").y, 30.0);
    }

    #[test]
    fn distribute_h_equal_spacing_between_centers() {
        let mut s = rects(&[
            (0.0, 0.0, 20.0, 20.0),
            (20.0, 0.0, 10.0, 20.0),
            (80.0, 0.0, 20.0, 20.0),
        ]);
        assert!(s.align_selected(AlignAction::DistributeH));
        // Middle node center → 50; w=10 → x=45.
        assert_eq!(bx(&s, "n11").x, 45.0);
        assert_eq!(bx(&s, "n10").x, 0.0);
        assert_eq!(bx(&s, "n12").x, 80.0);
    }

    #[test]
    fn distribute_v_equal_spacing_between_centers() {
        let mut s = rects(&[
            (0.0, 0.0, 20.0, 20.0),
            (0.0, 30.0, 20.0, 10.0),
            (0.0, 80.0, 20.0, 20.0),
        ]);
        assert!(s.align_selected(AlignAction::DistributeV));
        assert_eq!(bx(&s, "n11").y, 45.0);
    }

    #[test]
    fn distribute_under_three_is_no_op() {
        let mut s = rects(&[(0.0, 0.0, 20.0, 20.0), (40.0, 0.0, 20.0, 20.0)]);
        assert!(!s.align_selected(AlignAction::DistributeH));
        assert_eq!(s.history.past.len(), 0);
    }

    #[test]
    fn empty_selection_no_ops() {
        let mut s = rects(&[(0.0, 0.0, 20.0, 20.0)]);
        s.clear_selection();
        assert!(!s.align_selected(AlignAction::Left));
        assert_eq!(s.history.past.len(), 0);
    }

    #[test]
    fn already_aligned_skips_history() {
        let mut s = rects(&[(10.0, 0.0, 20.0, 20.0), (10.0, 50.0, 30.0, 20.0)]);
        assert!(!s.align_selected(AlignAction::Left));
        assert_eq!(s.history.past.len(), 0);
    }

    #[test]
    fn single_select_aligns_to_parent_frame() {
        let child = rect("n20", "c", 50.0, 50.0, 20.0, 20.0);
        let f = frame("n10", "f", 0.0, 0.0, 200.0, 100.0, vec![child]);
        let mut s = state_with(vec![f]);
        s.set_single_selection(NodeId::new("n20"));
        assert!(s.align_selected(AlignAction::Left));
        assert_eq!(bx(&s, "n20").x, 0.0);
    }

    #[test]
    fn single_select_center_h_uses_parent_local_content_center_with_one_undo_step() {
        let mut s = child_in_offset_parent_frame();

        assert!(s.align_selected(AlignAction::CenterH));
        assert_eq!(authored_local_position(&s, "n20"), (80.0, 25.0));
        assert_eq!(s.history.past.len(), 1);

        assert!(s.undo());
        assert_eq!(authored_local_position(&s, "n20"), (15.0, 25.0));
        assert!(s.redo());
        assert_eq!(authored_local_position(&s, "n20"), (80.0, 25.0));
    }

    #[test]
    fn single_select_center_v_uses_parent_local_content_center_with_one_undo_step() {
        let mut s = child_in_offset_parent_frame();

        assert!(s.align_selected(AlignAction::CenterV));
        assert_eq!(authored_local_position(&s, "n20"), (15.0, 45.0));
        assert_eq!(s.history.past.len(), 1);

        assert!(s.undo());
        assert_eq!(authored_local_position(&s, "n20"), (15.0, 25.0));
        assert!(s.redo());
        assert_eq!(authored_local_position(&s, "n20"), (15.0, 45.0));
    }

    #[test]
    fn single_select_center_v_uses_child_union_for_width_only_parent() {
        let child = rect("n20", "c", 15.0, 10.0, 40.0, 20.0);
        let sibling = rect("n21", "s", 100.0, 100.0, 20.0, 20.0);
        let mut parent = frame("n10", "f", 320.0, 240.0, 200.0, 120.0, vec![child, sibling]);
        let PenNode::Frame(frame_node) = &mut parent else {
            unreachable!();
        };
        frame_node.container.height = None;
        let mut s = state_with(vec![parent]);
        s.set_single_selection(NodeId::new("n20"));

        assert!(s.align_selected(AlignAction::CenterV));
        assert_eq!(authored_local_position(&s, "n20"), (15.0, 55.0));
        assert_eq!(s.history.past.len(), 1);

        assert!(s.undo());
        assert_eq!(authored_local_position(&s, "n20"), (15.0, 10.0));
    }

    #[test]
    fn single_select_center_h_uses_child_union_for_height_only_parent() {
        let child = rect("n20", "c", 10.0, 15.0, 20.0, 30.0);
        let sibling = rect("n21", "s", 100.0, 80.0, 20.0, 20.0);
        let mut parent = frame("n10", "f", 320.0, 240.0, 200.0, 120.0, vec![child, sibling]);
        let PenNode::Frame(frame_node) = &mut parent else {
            unreachable!();
        };
        frame_node.container.width = None;
        let mut s = state_with(vec![parent]);
        s.set_single_selection(NodeId::new("n20"));

        assert!(s.align_selected(AlignAction::CenterH));
        assert_eq!(authored_local_position(&s, "n20"), (55.0, 15.0));
        assert_eq!(s.history.past.len(), 1);

        assert!(s.undo());
        assert_eq!(authored_local_position(&s, "n20"), (10.0, 15.0));
    }

    #[test]
    fn single_select_top_level_no_ops() {
        let mut s = rects(&[(50.0, 50.0, 20.0, 20.0)]);
        assert!(!s.align_selected(AlignAction::Left));
        assert_eq!(s.history.past.len(), 0);
    }

    #[test]
    fn ancestor_in_set_skips_descendant_align() {
        let child = rect("n20", "c", 150.0, 50.0, 20.0, 20.0);
        let f = frame("n10", "f", 0.0, 0.0, 200.0, 200.0, vec![child]);
        let sibling = rect("n30", "s", 400.0, 0.0, 100.0, 100.0);
        let mut s = state_with(vec![f, sibling]);
        s.selection.set = vec![NodeId::new("n10"), NodeId::new("n20"), NodeId::new("n30")];
        s.selection.anchor = NodeId::new("n30");
        assert!(s.align_selected(AlignAction::Left));
        // Frame already at x=0; the child's parent-relative x stays 150.
        assert_eq!(bx(&s, "n10").x, 0.0);
        assert_eq!(bx(&s, "n20").x, 150.0);
        assert_eq!(bx(&s, "n30").x, 0.0);
    }
}
