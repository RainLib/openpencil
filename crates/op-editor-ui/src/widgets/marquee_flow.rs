//! Marquee-release commit shared by the native and web widget hosts.
//!
//! Their `widget_host/click.rs` / `widget_host/release_input.rs` twins
//! carried this screen→doc rect walk plus the additive / replace
//! selection branch as byte-identical copies. It is pure `EditorState`
//! mutation over a `LayoutScene` query, so it lives here and each host
//! keeps a thin forwarding method.

use op_editor_core::host_drag_state::MarqueeDragState;
use op_editor_core::{EditorState, NodeId};

use crate::layout_scene::{LayoutScene, NodeKind, SceneNode};
use crate::widgets::host_canvas_geometry::canvas_doc_point_unclamped;
use crate::Rect;

/// 2 screen-px marquee threshold (TS `useMarqueeStart`). Measured in
/// SCREEN pixels so it stays consistent regardless of canvas zoom.
const MARQUEE_THRESHOLD_PX: f32 = 2.0;

/// Whether `m` cleared the drag threshold — below it the gesture was a
/// click without a drag and the marquee commits nothing.
pub fn marquee_dragged(m: &MarqueeDragState) -> bool {
    let screen_dx = (m.current_screen_x - m.start_screen_x).abs();
    let screen_dy = (m.current_screen_y - m.start_screen_y).abs();
    if m.direct {
        return screen_dx * screen_dx + screen_dy * screen_dy > 16.0;
    }
    screen_dx >= MARQUEE_THRESHOLD_PX || screen_dy >= MARQUEE_THRESHOLD_PX
}

pub fn arm_direct_marquee(
    state: &mut EditorState,
    x: f32,
    y: f32,
    shift: bool,
) -> Option<MarqueeDragState> {
    if !state.editor_ui.canvas_direct_select_held || state.editor_ui.touch_chrome() {
        return None;
    }
    state.editor_ui.last_canvas_click = None;
    op_editor_core::host_press_transitions::clear_selection_on_empty_canvas_press(state, shift);
    Some(MarqueeDragState {
        start_screen_x: x,
        start_screen_y: y,
        current_screen_x: x,
        current_screen_y: y,
        additive: shift,
        direct: true,
    })
}

/// Convert a marquee drag (screen space) into a doc-space rect, ask the
/// resolved scene which nodes overlap it, and either replace or extend
/// the selection.
///
/// Returns `true` when the selection changed, so the host marks dirty.
/// Callers must have refreshed their `LayoutScene` — the hit query reads
/// it, not the document.
///
/// The `additive` branch is ADD-only: every hit joins the set and
/// already-selected hits stay selected (TS shift-marquee parity, which
/// never removes). A non-additive marquee that hit nothing leaves the
/// selection alone — the empty-marquee clear already happened at press
/// time.
///
/// The tail always runs `sync_entered_container_with_selection`: a
/// marquee selection landing outside the entered container steps out of
/// it (the selection-outside-exits rule). Only the native twin carried
/// this; the web twin's omission was a drift, and the sync is a no-op
/// unless a container is actually entered — which the web host reaches
/// through the same `clear_selection_on_empty_canvas_press` seam.
pub fn commit_marquee_selection(
    state: &mut EditorState,
    scene: &LayoutScene,
    m: &MarqueeDragState,
) -> bool {
    let p0 = canvas_doc_point_unclamped(state, m.start_screen_x, m.start_screen_y);
    let p1 = canvas_doc_point_unclamped(state, m.current_screen_x, m.current_screen_y);
    if !marquee_dragged(m) {
        if !m.direct {
            return false;
        }
        let Some(path) = scene.node_path_at_doc_point(p0, state.viewport.zoom) else {
            return false;
        };
        let path: Vec<_> = path.into_iter().map(NodeId::new).collect();
        let Some(target) = path.iter().take_while(|id| state.is_editable(id)).last() else {
            return false;
        };
        op_editor_core::host_drag_transitions::apply_canvas_press_selection(
            state,
            target.clone(),
            m.additive,
            &path,
        );
        return true;
    }
    let rect = Rect::xywh(
        p0.x.min(p1.x),
        p0.y.min(p1.y),
        (p1.x - p0.x).abs(),
        (p1.y - p0.y).abs(),
    );
    // `nodes_intersecting_doc_rect` queries the `LayoutScene` — it
    // returns the resolved-scene node id strings.
    let ids = if m.direct {
        let mut ids = Vec::new();
        if let Some(page) = scene.active_page() {
            for node in &page.children {
                direct_matches(state, node, rect, &mut ids);
            }
        }
        ids
    } else {
        scene.nodes_intersecting_doc_rect(rect)
    };
    let changed = if m.additive {
        let changed = !ids.is_empty();
        for id in ids {
            let ec_id = NodeId::new(&id);
            if m.direct || !state.is_selected(&ec_id) {
                state.toggle_selection(ec_id);
            }
        }
        changed
    } else if !ids.is_empty() {
        // Replace with the hit set; anchor = last hit.
        let ec_ids: Vec<NodeId> = ids.iter().map(NodeId::new).collect();
        let anchor = ec_ids.last().cloned().unwrap_or(NodeId::NONE);
        state.selection.set = ec_ids;
        state.selection.anchor = anchor;
        true
    } else {
        false
    };
    state.sync_entered_container_with_selection();
    changed
}

fn direct_matches(state: &EditorState, node: &SceneNode, marquee: Rect, out: &mut Vec<String>) {
    if node.hidden {
        return;
    }
    let bounds = node.aggregate_bounds();
    let end = bounds.origin + bounds.size;
    let marquee_end = marquee.origin + marquee.size;
    if bounds.size.min_element() <= 0.0
        || bounds.origin.x > marquee_end.x
        || bounds.origin.y > marquee_end.y
        || end.x < marquee.origin.x
        || end.y < marquee.origin.y
        || !state.is_editable(&NodeId::new(&node.id))
    {
        return;
    }
    if matches!(node.kind, NodeKind::Frame | NodeKind::Group)
        && !(marquee.contains(bounds.origin) && marquee.contains(end))
    {
        for child in node.visible_children() {
            direct_matches(state, child, marquee, out);
        }
    } else {
        out.push(node.id.clone());
    }
}
