//! Canvas node-drag flow shared by the native and web widget hosts.
//!
//! The two hosts' `widget_host/canvas_select_drag.rs` and
//! `widget_host/node_drag.rs` twins used to carry this whole
//! read-plan / mutate / preview pipeline as a verbatim copy-paste run.
//! Everything below reads the layout scene and mutates `EditorState`
//! only, so it stays wasm32-clean; the hosts keep the platform tail
//! (`refresh_layout_scene`, `scene_cache.invalidate`, `mark_dirty`,
//! layout transitions, drag-state bookkeeping) in thin wrappers.

use jian_ops_schema::node::PenNode;
use op_editor_core::drag_mutators::{
    auto_layout_direction, parent_of, DragDropTarget, FlexDirection,
};
use op_editor_core::editor_ui_state::{CanvasDropIndicator, CanvasOverlayLine, CanvasOverlayRect};
use op_editor_core::PenNodeExt;
use op_editor_core::{EditorState, NodeId};

use crate::layout_scene::{LayoutScene, SceneNode, ScenePage};
use crate::scene_bounds::{node_transform, BoundsAcc};
use crate::{Point2D, Rect};

#[path = "drag_flow_fixed_frame_lift.rs"]
mod fixed_frame_lift;
pub use fixed_frame_lift::{try_lift_fixed_frame_to_root, FixedFrameLift};

pub use super::drag_flow_index::{
    build_canvas_drop_index, plan_drag_commit_indexed, CanvasDropIndex,
};

/// Read-phase summary of one dragged node — collected before any
/// mutation so no document / scene borrow survives into the mutators.
#[derive(Clone)]
pub struct DragCommitPlan {
    /// Where the node should land, or `None` when the drop is a no-op.
    pub target: Option<DragDropTarget>,
    /// Absolute bounds the node occupies at the drop point.
    pub dropped_bounds: Rect,
    /// Ghost / target / insertion overlay for the live drop preview.
    pub indicator: Option<CanvasDropIndicator>,
}

/// Result of one live-preview step on a single-selection drag.
pub struct LiveDragPreview {
    /// The preview reordered / reparented the tree.
    pub mutated: bool,
    /// Bounds the drag overlay should ghost at, when the node stayed
    /// inside its current auto-layout parent.
    pub overlay_bounds: Option<Rect>,
    /// Scene snapshot captured only when the preview is about to mutate
    /// the document. Hosts use it to animate sibling reflow.
    pub before_scene: Option<LayoutScene>,
}

/// A flex reorder changes the in-flow slot while the artwork remains held
/// under the pointer. Advance its last painted position by the new pointer
/// step, then express that position relative to the current slot. Release
/// uses a zero step to commit exactly what the last held frame displayed.
pub fn drop_delta(
    scene: &LayoutScene,
    id: &NodeId,
    floating: Option<Rect>,
    step: (f64, f64),
    total: (f64, f64),
) -> (f64, f64) {
    let Some(previous) = floating else {
        return total;
    };
    let Some(node) = scene.active_page().and_then(|page| page.find(id.as_str())) else {
        return total;
    };
    let slot = node.aggregate_bounds().origin;
    (
        f64::from(previous.origin.x - slot.x) + step.0,
        f64::from(previous.origin.y - slot.y) + step.1,
    )
}

/// A nested frame must fit the world-space extent of the whole selection.
/// The native pointer-rate path captures this once with its drop index.
pub(super) fn dragged_size(state: &EditorState, page: &ScenePage, id: &NodeId) -> Point2D {
    fn collect(
        nodes: &[SceneNode],
        ids: &[NodeId],
        remaining: &mut usize,
        parent: glam::Affine2,
        bounds: &mut BoundsAcc,
    ) {
        for node in nodes {
            let world = parent * node_transform(node);
            if ids.iter().any(|id| id.as_str() == node.id) {
                let rect = node.aggregate_bounds();
                let half = rect.size * 0.5;
                let centre = world.transform_point2(rect.origin + half);
                let extent =
                    world.matrix2.x_axis.abs() * half.x + world.matrix2.y_axis.abs() * half.y;
                let (lo, hi) = (centre - extent, centre + extent);
                bounds.add(lo.x, lo.y, hi.x, hi.y);
                *remaining -= 1;
            }
            if *remaining > 0 {
                collect(&node.children, ids, remaining, world, bounds);
            }
            if *remaining == 0 {
                break;
            }
        }
    }
    let ids = if state.selection.set.contains(id) {
        state.selection.set.as_slice()
    } else {
        std::slice::from_ref(id)
    };
    let mut remaining = ids.len();
    let mut bounds = BoundsAcc::new();
    collect(
        &page.children,
        ids,
        &mut remaining,
        glam::Affine2::IDENTITY,
        &mut bounds,
    );
    bounds.into_rect().map_or(Point2D::ZERO, |rect| rect.size)
}

struct ContainerDropCandidate {
    parent_id: NodeId,
    bounds: Rect,
    flex: Option<FlexDirection>,
    index: usize,
    insertion: Option<CanvasOverlayLine>,
}

/// Read phase — gather everything the commit needs as owned data.
///
/// `total_dx` / `total_dy` are the gesture's net doc-space travel since
/// the press; flex children never doc-translate during a drag, so that
/// delta is the only record of where the user dropped them.
pub fn plan_drag_commit(
    state: &EditorState,
    scene: &LayoutScene,
    id: &NodeId,
    total_dx: f64,
    total_dy: f64,
    excluded_ids: &[NodeId],
) -> Option<DragCommitPlan> {
    let children = state.active_children();
    let current_parent = parent_of(children, id);
    let current_parent_flex = current_parent
        .as_ref()
        .and_then(|parent_id| op_editor_core::walkers::find_node(children, parent_id))
        .and_then(auto_layout_direction);
    let page = scene.active_page()?;
    let node_scene = page.find(id.as_str())?;
    let mut nb = node_scene.aggregate_bounds();
    if current_parent_flex.is_some() {
        // Flex children never doc-translate during the drag — the
        // accumulated cursor delta is where the user dropped them.
        nb.origin.x += total_dx as f32;
        nb.origin.y += total_dy as f32;
    }
    let center = Point2D::new(nb.origin.x + nb.size.x / 2.0, nb.origin.y + nb.size.y / 2.0);
    let candidate = container_drop_candidate(state, page, id, center, nb, excluded_ids);
    let mut indicator = None;
    let target = if let Some(candidate) = candidate {
        let same_parent = current_parent.as_ref() == Some(&candidate.parent_id);
        if same_parent && candidate.flex.is_none() {
            None
        } else {
            indicator = candidate.flex.map(|_| CanvasDropIndicator {
                ghost: overlay_rect(nb),
                target: Some(overlay_rect(candidate.bounds)),
                insertion: candidate.insertion,
            });
            Some(DragDropTarget::Container {
                parent_id: candidate.parent_id,
                parent_abs_x: candidate.bounds.origin.x as f64,
                parent_abs_y: candidate.bounds.origin.y as f64,
                index: candidate.index,
            })
        }
    } else if current_parent.is_some() {
        indicator = Some(CanvasDropIndicator {
            ghost: overlay_rect(nb),
            target: None,
            insertion: None,
        });
        Some(DragDropTarget::PageRoot { index: 0 })
    } else {
        None
    };
    Some(DragCommitPlan {
        target,
        dropped_bounds: nb,
        indicator,
    })
}

/// Mutation phase — apply the planned reparent / reorder.
pub fn apply_drag_commit(state: &mut EditorState, id: &NodeId, plan: DragCommitPlan) -> bool {
    let Some(target) = plan.target else {
        return false;
    };
    let bounds = plan.dropped_bounds;
    state.move_node_to_drop_target(
        id,
        target,
        bounds.origin.x as f64,
        bounds.origin.y as f64,
        bounds.size.x as f64,
        bounds.size.y as f64,
    )
}

/// Release commit for the whole selection: a node dropped into another
/// container reparents there; a node dropped outside every container
/// becomes a page root; a child dropped within an auto-layout parent
/// re-inserts at the midpoint-derived sibling index. Free-layout
/// children were already translated live.
///
/// Returns `true` when the tree changed — the caller then invalidates
/// its scene cache (the drag snapshot already consumed this gesture's
/// document revision) and repaints.
pub fn commit_node_drag(
    state: &mut EditorState,
    scene: &LayoutScene,
    total_dx: f64,
    total_dy: f64,
    excluded_ids: &[NodeId],
) -> bool {
    let ids = state.selection.set.clone();
    let mut mutated = false;
    for id in &ids {
        let Some(plan) = plan_drag_commit(state, scene, id, total_dx, total_dy, excluded_ids)
        else {
            continue;
        };
        mutated |= apply_drag_commit(state, id, plan);
    }
    mutated
}

/// Recompute the drop indicator for the anchor node without mutating
/// the tree (the multi-selection preview path).
pub fn refresh_drop_indicator(
    state: &mut EditorState,
    scene: &LayoutScene,
    total_dx: f64,
    total_dy: f64,
    excluded_ids: &[NodeId],
) {
    let id = state.selection.anchor.clone();
    let next = if id.is_real() {
        plan_drag_commit(state, scene, &id, total_dx, total_dy, excluded_ids)
            .and_then(|plan| plan.indicator)
    } else {
        None
    };
    if state.editor_ui.canvas_drop_indicator != next {
        state.editor_ui.canvas_drop_indicator = next;
    }
}

/// Single-selection live preview: reorder inside the current
/// auto-layout parent, attach immediately to a free-positioned frame,
/// or follow the pointer at the page root while awaiting a flex drop.
///
/// `None` means the node has no plan at all — the indicator was
/// cleared and the caller must leave its overlay bounds untouched.
pub fn apply_live_drag_preview(
    state: &mut EditorState,
    scene: &LayoutScene,
    id: &NodeId,
    total_dx: f64,
    total_dy: f64,
    excluded_ids: &[NodeId],
) -> Option<LiveDragPreview> {
    let Some(plan) = plan_drag_commit(state, scene, id, total_dx, total_dy, excluded_ids) else {
        state.editor_ui.canvas_drop_indicator = None;
        return None;
    };
    let (current_parent, current_index) =
        op_editor_core::walkers::find_parent_and_index(state.active_children(), id)?;
    Some(apply_live_drag_preview_plan(
        state,
        scene,
        id,
        current_parent,
        current_index,
        plan,
    ))
}

/// Single-selection live preview backed by a gesture-scoped drop index.
pub fn apply_live_drag_preview_indexed(
    state: &mut EditorState,
    scene: &LayoutScene,
    index: &CanvasDropIndex,
    id: &NodeId,
    total_dx: f64,
    total_dy: f64,
) -> Option<LiveDragPreview> {
    let Some(plan) = plan_drag_commit_indexed(scene, index, total_dx, total_dy) else {
        state.editor_ui.canvas_drop_indicator = None;
        return None;
    };
    Some(apply_indexed_drag_plan(state, scene, index, id, plan))
}

/// Apply a plan already resolved by a host against this gesture index.
pub fn apply_indexed_drag_plan(
    state: &mut EditorState,
    scene: &LayoutScene,
    index: &CanvasDropIndex,
    id: &NodeId,
    plan: DragCommitPlan,
) -> LiveDragPreview {
    apply_live_drag_preview_plan(
        state,
        scene,
        id,
        index.current_parent().cloned(),
        index.current_index(),
        plan,
    )
}

fn apply_live_drag_preview_plan(
    state: &mut EditorState,
    scene: &LayoutScene,
    id: &NodeId,
    current_parent: Option<NodeId>,
    current_index: usize,
    plan: DragCommitPlan,
) -> LiveDragPreview {
    let bounds = plan.dropped_bounds;
    let planned_indicator = plan.indicator.clone();
    let mut indicator = None;
    let mut mutated = false;
    let mut overlay_bounds = None;
    let mut before_scene = None;
    if let Some(target) = plan.target.clone() {
        match target {
            DragDropTarget::Container {
                ref parent_id,
                index,
                ..
            } if current_parent.as_ref() == Some(parent_id) => {
                overlay_bounds = Some(bounds);
                if current_index != index {
                    before_scene = Some(scene.clone());
                    mutated |= apply_drag_commit(state, id, plan);
                }
            }
            // Both the page root and free-positioned frames can accept
            // the current coordinates immediately, without an insertion slot.
            _ if planned_indicator
                .as_ref()
                .and_then(|hint| hint.target)
                .is_none() =>
            {
                before_scene = Some(scene.clone());
                mutated |= apply_drag_commit(state, id, plan);
            }
            DragDropTarget::Container { .. } if current_parent.is_some() => {
                before_scene = Some(scene.clone());
                mutated |= state.move_node_to_drop_target(
                    id,
                    DragDropTarget::PageRoot { index: 0 },
                    bounds.origin.x as f64,
                    bounds.origin.y as f64,
                    bounds.size.x as f64,
                    bounds.size.y as f64,
                );
                indicator = planned_indicator;
            }
            _ => {
                indicator = planned_indicator;
            }
        }
    }
    if state.editor_ui.canvas_drop_indicator != indicator {
        state.editor_ui.canvas_drop_indicator = indicator;
    }
    LiveDragPreview {
        mutated,
        overlay_bounds,
        before_scene,
    }
}

/// Scene ids the incremental drag patch may translate: exactly what
/// `translate_selected` moved in the document — editable nodes only
/// (locked / hidden are skipped there) and not flex-flow children
/// (positioned by their parent). Otherwise the scene would drift nodes
/// the doc never moved, then snap back on the release-time
/// reconversion.
pub fn drag_scene_translate_ids(state: &EditorState) -> Vec<String> {
    let children = state.active_children();
    state
        .selection
        .set
        .iter()
        .filter(|id| {
            state.is_editable(id) && !op_editor_core::walkers::is_flow_child_of_flex(children, id)
        })
        .map(|id| id.as_str().to_string())
        .collect()
}

/// A successful single-selection document translation already established
/// the source is editable and not in flex flow. Patch just that scene path,
/// with no second search of unrelated sibling subtrees.
pub fn translate_drag_anchor(scene: &mut LayoutScene, id: &NodeId, dx: f32, dy: f32) -> bool {
    fn patch(nodes: &mut [SceneNode], id: &str, dx: f32, dy: f32) -> bool {
        if let Some(node) = nodes.iter_mut().find(|node| node.id == id) {
            jian_scene::layout_scene_binding::translate_subtree(node, dx, dy);
            return true;
        }
        nodes
            .iter_mut()
            .any(|node| patch(&mut node.children, id, dx, dy))
    }
    scene
        .pages
        .get_mut(scene.active_page_index)
        .is_some_and(|page| patch(&mut page.children, id.as_str(), dx, dy))
}

fn container_drop_candidate(
    state: &EditorState,
    page: &ScenePage,
    dragged_id: &NodeId,
    point: Point2D,
    dragged_bounds: Rect,
    excluded_ids: &[NodeId],
) -> Option<ContainerDropCandidate> {
    let children = state.active_children();
    let source = op_editor_core::walkers::find_node(children, dragged_id)?;
    let fit = if state.editor_ui.canvas_direct_select_held {
        None
    } else {
        Some(dragged_size(state, page, dragged_id))
    };
    deepest_container_at(children, source, point, page, excluded_ids, fit).map(
        |(parent_id, bounds, flex)| {
            let (index, insertion) = if let Some(dir) = flex {
                flex_insert_preview(children, page, &parent_id, dragged_id, dragged_bounds, dir)
            } else {
                (0, None)
            };
            ContainerDropCandidate {
                parent_id,
                bounds,
                flex,
                index,
                insertion,
            }
        },
    )
}

fn deepest_container_at(
    nodes: &[PenNode],
    source: &PenNode,
    point: Point2D,
    page: &ScenePage,
    excluded_ids: &[NodeId],
    fit: Option<Point2D>,
) -> Option<(NodeId, Rect, Option<FlexDirection>)> {
    let mut level = nodes;
    let mut path = Vec::new();
    while let Some((node, children, bounds)) = level.iter().rev().find_map(|node| {
        let children = node.children()?;
        let node_id = NodeId::new(node.id_str());
        if excluded_ids.contains(&node_id)
            || op_editor_core::walkers::descendant_contains(source, &node_id)
        {
            return None;
        }
        let bounds = page.find(node.id_str())?.bounds;
        rect_contains(bounds, point).then_some((node, children, bounds))
    }) {
        path.push((node, bounds));
        level = children;
    }
    let (node, bounds) = accepted_frame(&path, fit, |(node, rect)| {
        (matches!(node, PenNode::Frame(_)), rect.size)
    })?;
    Some((
        NodeId::new(node.id_str()),
        *bounds,
        auto_layout_direction(node),
    ))
}

/// A direct hit on a page root, or a modifier-assisted drop, may use a
/// smaller receiver. When a nested receiver is too small, even ancestors
/// must fit the dragged world's width and height.
pub(super) fn accepted_frame<T>(
    path: &[T],
    fit: Option<Point2D>,
    geometry: impl Fn(&T) -> (bool, Point2D),
) -> Option<&T> {
    let Some(size) = fit.filter(|_| path.len() > 1) else {
        return path.last();
    };
    path.iter().rev().find(|target| {
        let (is_frame, available) = geometry(target);
        is_frame && available.cmpge(size).all()
    })
}

fn flex_insert_preview(
    nodes: &[PenNode],
    page: &ScenePage,
    parent_id: &NodeId,
    dragged_id: &NodeId,
    dragged_bounds: Rect,
    dir: FlexDirection,
) -> (usize, Option<CanvasOverlayLine>) {
    let Some(parent) = op_editor_core::walkers::find_node(nodes, parent_id) else {
        return (0, None);
    };
    let Some(parent_scene) = page.find(parent_id.as_str()) else {
        return (0, None);
    };
    let parent_bounds = parent_scene.bounds;
    let vertical = matches!(dir, FlexDirection::Vertical);
    let drag_mid = if vertical {
        dragged_bounds.origin.y + dragged_bounds.size.y / 2.0
    } else {
        dragged_bounds.origin.x + dragged_bounds.size.x / 2.0
    };
    let mut index = parent
        .children()
        .map(|children| {
            children
                .iter()
                .filter(|node| node.id_str() != dragged_id.as_str())
                .count()
        })
        .unwrap_or(0);
    if let Some(children) = parent.children() {
        for (i, child) in children
            .iter()
            .filter(|node| node.id_str() != dragged_id.as_str())
            .enumerate()
        {
            let Some(scene) = page.find(child.id_str()) else {
                continue;
            };
            let bounds = scene.aggregate_bounds();
            let mid = if vertical {
                bounds.origin.y + bounds.size.y / 2.0
            } else {
                bounds.origin.x + bounds.size.x / 2.0
            };
            if drag_mid < mid {
                index = i;
                break;
            }
        }
    }
    let insertion = flex_insertion_line(parent, page, parent_bounds, dragged_id, index, vertical);
    (index, insertion)
}

fn flex_insertion_line(
    parent: &PenNode,
    page: &ScenePage,
    parent_bounds: Rect,
    dragged_id: &NodeId,
    index: usize,
    vertical: bool,
) -> Option<CanvasOverlayLine> {
    let siblings: Vec<Rect> = parent
        .children()?
        .iter()
        .filter(|node| node.id_str() != dragged_id.as_str())
        .filter_map(|node| {
            page.find(node.id_str())
                .map(|scene| scene.aggregate_bounds())
        })
        .collect();
    insertion_line(parent_bounds, &siblings, index, vertical)
}

/// The marker spans the parent on its cross axis. Its position falls
/// mid-gap, including the padding between the first or last child and
/// the frame. An empty frame has only its drop outline.
pub(super) fn insertion_line(
    frame: Rect,
    siblings: &[Rect],
    index: usize,
    vertical: bool,
) -> Option<CanvasOverlayLine> {
    if siblings.is_empty() {
        return None;
    }
    let axis = |r: Rect| {
        if vertical {
            (r.origin.y, r.origin.y + r.size.y)
        } else {
            (r.origin.x, r.origin.x + r.size.x)
        }
    };
    let index = index.min(siblings.len());
    let before = if index == 0 {
        axis(frame).0
    } else {
        axis(siblings[index - 1]).1
    };
    let after = siblings
        .get(index)
        .map_or(axis(frame).1, |next| axis(*next).0);
    let mid = f64::from((before + after) * 0.5);
    if vertical {
        Some(CanvasOverlayLine::new(
            frame.origin.x.into(),
            mid,
            (frame.origin.x + frame.size.x).into(),
            mid,
        ))
    } else {
        Some(CanvasOverlayLine::new(
            mid,
            frame.origin.y.into(),
            mid,
            (frame.origin.y + frame.size.y).into(),
        ))
    }
}

fn rect_contains(rect: Rect, point: Point2D) -> bool {
    point.x >= rect.origin.x
        && point.x <= rect.origin.x + rect.size.x
        && point.y >= rect.origin.y
        && point.y <= rect.origin.y + rect.size.y
}

fn overlay_rect(rect: Rect) -> CanvasOverlayRect {
    CanvasOverlayRect::new(
        rect.origin.x as f64,
        rect.origin.y as f64,
        rect.size.x as f64,
        rect.size.y as f64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_drop_frames_must_fit_the_rotated_selection_on_both_axes() {
        let doc = jian_ops_schema::load_str(r#"{"version":"1.0.0","children":[
          {"type":"rectangle","id":"moving","x":100,"y":100,"width":120,"height":40,"rotation":90},
          {"type":"frame","id":"outer","x":90,"y":50,"width":220,"height":220,"layout":"none","children":[
            {"type":"frame","id":"inner","x":15,"y":0,"width":150,"height":90,"layout":"none","children":[]}]},
          {"type":"rectangle","id":"other","x":400,"y":20,"width":30,"height":30}]}"#).unwrap().value;
        let mut state = EditorState::from_document(doc);
        let id = NodeId::new("moving");
        state.set_single_selection(id.clone());
        let scene = op_pen_loader::editor_state_to_layout_scene(&state);
        let page = scene.active_page().unwrap();
        let size = dragged_size(&state, page, &id);
        assert!((size.x - 40.0).abs() < 0.001 && (size.y - 120.0).abs() < 0.001);
        for (force, expected) in [(false, "outer"), (true, "inner")] {
            state.editor_ui.canvas_direct_select_held = force;
            let index = build_canvas_drop_index(&state, &scene, &id, &[]).unwrap();
            let indexed = plan_drag_commit_indexed(&scene, &index, 0.0, 0.0).unwrap();
            let regular = plan_drag_commit(&state, &scene, &id, 0.0, 0.0, &[]).unwrap();
            for plan in [indexed, regular] {
                assert!(
                    matches!(plan.target, Some(DragDropTarget::Container { parent_id, .. }) if parent_id.as_str() == expected)
                );
            }
        }
        state.toggle_selection(NodeId::new("other"));
        assert!(dragged_size(&state, page, &id).x > 285.0);

        let exact = Point2D::new(40., 120.);
        let small = Point2D::new(50., 100.);
        let test =
            |path: &[Point2D]| accepted_frame(path, Some(exact), |extent| (true, *extent)).copied();
        assert_eq!(test(&[small]), Some(small));
        assert_eq!(test(&[small, small]), None);
        assert_eq!(test(&[small, exact]), Some(exact));
    }

    #[test]
    fn flex_insertion_spans_the_frame_midway_between_adjacent_edges() {
        let frame = Rect::xywh(10.0, 20.0, 200.0, 160.0);
        let siblings = [
            Rect::xywh(30.0, 40.0, 40.0, 20.0),
            Rect::xywh(90.0, 80.0, 40.0, 20.0),
        ];
        for (index, y) in [(0, 30.0), (1, 70.0), (2, 140.0)] {
            assert_eq!(
                insertion_line(frame, &siblings, index, true),
                Some(CanvasOverlayLine::new(10.0, y, 210.0, y))
            );
        }
        for (index, x) in [(0, 20.0), (1, 80.0), (2, 170.0)] {
            assert_eq!(
                insertion_line(frame, &siblings, index, false),
                Some(CanvasOverlayLine::new(x, 20.0, x, 180.0))
            );
        }
        assert_eq!(insertion_line(frame, &[], 0, true), None);
    }
}
