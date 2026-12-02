use super::*;
use crate::collab_ui_state::{AuthenticatedCollabSession, CollabConnectionPhase, CollabUiRole};
use crate::primary_gradient::{self as gradient, GradientDragKind, GradientField};
use crate::test_support::{frame, rect, state_with};
use crate::walkers::find_node;
use serde_json::json;

// R135 rich Copy, Path-local 68 × 22, before the white-grip gestures.
const BASELINE: [[f64; 2]; 2] = [[0.0, 0.0], [1.0, 0.0]];
const PULLED_START: [f64; 2] = [-17.0 / 68.0, -15.0 / 22.0];
const FREE_END: [f64; 2] = [86.0 / 68.0, 31.0 / 22.0];

fn path(id: &str) -> PenNode {
    serde_json::from_value(json!({
        "type": "path", "id": id, "name": "gradient-target",
        "x": 22, "y": 98, "width": 68, "height": 22, "opacity": 0.875,
        "d": "M 0 0 L 68 0 L 68 22 L 0 22 Z", "closed": true,
        "stroke": {"thickness": 1.5, "align": "inside", "fill": [
            {"type": "solid", "color": "#133742"}
        ]},
        "fill": [
            {"type": "linear_gradient", "angle": 90,
                "boxGeometry": {"center": [0.5, 0.0], "length": 1.0},
                "opacity": 0.75, "blendMode": "multiply", "explain": "unchanged paint",
                "stops": [{"offset": 0, "color": "#08bb68"}, {"offset": 1, "color": "#d92bfc"}]},
            {"type": "solid", "color": "#000001", "opacity": 0.125}
        ]
    }))
    .unwrap()
}

fn fixture() -> EditorState {
    let board = frame(
        "board",
        "artwork",
        100.0,
        200.0,
        260.0,
        150.0,
        vec![path("target")],
    );
    let mut s = state_with(vec![board, path("other")]);
    s.set_single_selection(NodeId::new("target"));
    s
}

fn fill(node: &PenNode) -> &LinearGradientBody {
    let PenNode::Path(path) = node else {
        panic!("expected Path")
    };
    let PenFill::LinearGradient(fill) = &path.fill.as_ref().unwrap()[0] else {
        panic!("expected the first Linear fill");
    };
    fill
}

fn fill_mut(node: &mut PenNode) -> &mut LinearGradientBody {
    let PenNode::Path(path) = node else {
        panic!("expected Path")
    };
    let PenFill::LinearGradient(fill) = &mut path.fill.as_mut().unwrap()[0] else {
        panic!("expected the first Linear fill");
    };
    fill
}

fn target_mut(s: &mut EditorState) -> &mut PenNode {
    find_node_mut(s.active_children_mut(), &NodeId::new("target")).unwrap()
}

fn assert_only_pose_changed(before: &PenNode, after: &PenNode) {
    let mut restored = after.clone();
    let (old, actual) = (fill(before), fill_mut(&mut restored));
    actual.angle = old.angle;
    actual.box_geometry = old.box_geometry;
    assert_eq!(&restored, before);
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-12, "{a:.17} != {b:.17}");
}

// Forward check after publishing/loading. This is the inverse's oracle,
// initialized with the stored fields rather than the transient point pair.
fn assert_stored_endpoints(fill: &LinearGradientBody, expected: [[f64; 2]; 2]) {
    let box_geometry = fill.box_geometry.unwrap();
    let (sin, cos) = fill.angle.unwrap_or(0.0).to_radians().sin_cos();
    let axis = [sin, -cos];
    for (point, sign) in expected.into_iter().zip([-0.5, 0.5]) {
        for i in 0..2 {
            near(
                box_geometry.center[i] + sign * box_geometry.length * axis[i],
                point[i],
            );
        }
    }
}

#[test]
fn white_start_preview_moves_only_the_start_and_publishes_one_undoable_edit() {
    let mut s = fixture();
    let original = s.doc.clone();
    let revision = s.document_revision();
    let selection = s.selection.clone();
    let before = s.selected_node().unwrap().clone();
    assert!(!endpoints_available(&s));
    assert!(gradient::open(&mut s));
    assert!(endpoints_available(&s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::Start, BASELINE));
    assert_eq!(endpoint_drag_kind(&s), Some(LinearEndpoint::Start));
    assert_eq!(gradient::drag_kind(&s), None);
    assert!(endpoint_preview(&s).is_none());
    assert!(!begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(!gradient::begin_drag(&mut s, GradientDragKind::Position, 0));
    assert!(!gradient::begin_canvas_insert(&mut s, 0.5));
    assert!(update_endpoint_drag(&mut s, [-0.1, -0.2]));
    assert!(update_endpoint_drag(&mut s, PULLED_START));
    assert!(!update_endpoint_drag(&mut s, PULLED_START));

    let preview = endpoint_preview(&s).unwrap();
    assert_eq!(preview.endpoints, [PULLED_START, BASELINE[1]]);
    near(preview.angle_deg, 118.61045966596521);
    assert_eq!(preview.geometry.center, [0.375, -0.3409090909090909]);
    near(preview.geometry.length, 1.4238595552433715);

    let roots = endpoint_preview_roots(&s).unwrap();
    let proposed = find_node(&roots, &s.selection.anchor).unwrap();
    assert_only_pose_changed(&before, proposed);
    assert_eq!(roots[1], s.active_children()[1]);
    assert_stored_endpoints(fill(proposed), preview.endpoints);
    assert_eq!(s.doc, original);
    assert_eq!(s.document_revision(), revision);
    assert!(!s.is_dirty());
    assert!(!s.history.can_undo());
    assert_eq!(s.selection, selection);

    assert!(finish_endpoint_drag(&mut s));
    assert!(!finish_endpoint_drag(&mut s));
    assert_eq!(endpoint_drag_kind(&s), None);
    assert_eq!(s.active_children(), roots.as_slice());
    assert_eq!(s.selection, selection);
    assert_ne!(s.document_revision(), revision);
    assert_eq!(s.history.past.len(), 1);
    let edited = s.doc.clone();
    assert!(s.undo());
    assert_eq!(s.doc, original);
    assert!(!s.history.can_undo());
    assert!(s.redo());
    assert_eq!(s.doc, edited);
}

#[test]
fn white_free_end_survives_finish_then_close_and_canonical_save_reopen() {
    let mut s = fixture();
    let before = s.selected_node().unwrap().clone();
    assert!(gradient::open(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(update_endpoint_drag(&mut s, FREE_END));
    let preview = endpoint_preview(&s).unwrap();
    assert_eq!(preview.endpoints, [BASELINE[0], FREE_END]);
    near(preview.angle_deg, 138.09097000354052);
    near(preview.geometry.center[0], 0.6323529411764706);
    near(preview.geometry.center[1], 0.7045454545454546);
    near(preview.geometry.length, 1.8934144181717791);
    // The caller can implement commit-on-close without any Escape policy here.
    assert!(finish_endpoint_drag(&mut s));
    assert!(gradient::close(&mut s));
    assert_eq!(s.history.past.len(), 1);
    let saved = serde_json::to_string(&s.doc).unwrap();
    let reopened = jian_ops_schema::load_str(&saved).unwrap().value;
    let mut reopened = EditorState::from_document(reopened);
    reopened.set_single_selection(NodeId::new("target"));
    let cold = reopened.selected_node().unwrap();
    assert_stored_endpoints(fill(cold), [BASELINE[0], FREE_END]);
    assert_only_pose_changed(&before, cold);
    assert!(reopened.history.past.is_empty());
    assert_eq!(endpoint_drag_kind(&reopened), None);
}

#[test]
fn stationary_and_retraced_drags_do_not_reencode_the_original_pose() {
    for (angle, pair) in [(Some(450.0), BASELINE), (None, [[0.5, 0.5], [0.5, -0.5]])] {
        let mut s = fixture();
        fill_mut(target_mut(&mut s)).angle = angle;
        let baseline_json = serde_json::to_vec(&s.doc).unwrap();
        let revision = s.document_revision();
        assert!(gradient::open(&mut s));
        assert!(begin_endpoint_drag(&mut s, LinearEndpoint::Start, pair));
        assert!(!update_endpoint_drag(&mut s, pair[0]));
        assert!(finish_endpoint_drag(&mut s));
        assert!(begin_endpoint_drag(&mut s, LinearEndpoint::Start, pair));
        assert!(update_endpoint_drag(&mut s, PULLED_START));
        assert!(update_endpoint_drag(&mut s, pair[0]));
        assert!(endpoint_preview(&s).is_none());
        assert!(endpoint_preview_roots(&s).is_none());
        assert!(finish_endpoint_drag(&mut s));
        assert_eq!(serde_json::to_vec(&s.doc).unwrap(), baseline_json);
        assert_eq!(s.document_revision(), revision);
        assert!(!s.history.can_undo());
    }
}

#[test]
fn invalid_geometry_never_overwrites_the_last_valid_endpoint_preview() {
    let mut s = fixture();
    assert!(gradient::open(&mut s));
    let a = 1.25_f64;
    let b = f64::from_bits(a.to_bits() + 1);
    assert!(invert([[a, 0.0], [b, 0.0]]).is_none());
    for pair in [
        [[0.0, 0.0], [0.0, 0.0]],
        [[0.0, 0.0], [f64::INFINITY, 0.0]],
        [[-f64::MAX, 0.0], [f64::MAX, 0.0]],
    ] {
        assert!(!begin_endpoint_drag(&mut s, LinearEndpoint::End, pair));
    }
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(!update_endpoint_drag(&mut s, BASELINE[0]));
    assert!(endpoint_preview(&s).is_none());
    assert!(update_endpoint_drag(&mut s, [-1.2, 0.0]));
    let previous = endpoint_preview(&s);
    assert_eq!(previous.unwrap().angle_deg, 270.0);
    for point in [BASELINE[0], [f64::NAN, 0.0], [0.0, f64::NEG_INFINITY]] {
        assert!(!update_endpoint_drag(&mut s, point));
        assert_eq!(endpoint_preview(&s), previous);
    }
    assert!(finish_endpoint_drag(&mut s));
    assert_stored_endpoints(fill(s.selected_node().unwrap()), [[0.0, 0.0], [-1.2, 0.0]]);
}

#[test]
fn all_shared_cancel_entrypoints_discard_white_geometry_without_a_revision() {
    let cancellations: [fn(&mut EditorState) -> bool; 4] = [
        cancel_endpoint_drag,
        gradient::cancel_drag,
        gradient::cancel_canvas_drag,
        gradient::close,
    ];
    for cancel in cancellations {
        let mut s = fixture();
        let original = s.doc.clone();
        let rev = s.document_revision();
        assert!(gradient::open(&mut s));
        assert!(begin_endpoint_drag(&mut s, LinearEndpoint::Start, BASELINE));
        assert!(update_endpoint_drag(&mut s, PULLED_START));
        assert!(cancel(&mut s));
        assert_eq!(s.doc, original);
        assert_eq!(s.document_revision(), rev);
        assert!(!s.history.can_undo());
        assert!(endpoint_preview_roots(&s).is_none());
        assert!(!finish_endpoint_drag(&mut s));
    }
}

#[test]
fn changed_selection_or_page_cannot_take_a_held_endpoint_commit() {
    let mut s = fixture();
    let original = s.doc.clone();
    assert!(gradient::open(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::Start, BASELINE));
    assert!(update_endpoint_drag(&mut s, PULLED_START));
    s.set_single_selection(NodeId::new("other"));
    assert_eq!(endpoint_drag_kind(&s), Some(LinearEndpoint::Start));
    assert!(endpoint_preview_roots(&s).is_none());
    assert!(finish_endpoint_drag(&mut s));
    assert_eq!(s.selection.anchor.as_str(), "other");
    assert_eq!(s.doc, original);
    assert!(!s.history.can_undo());

    let doc = serde_json::from_value(json!({"version": "1.0.0", "pages": [
        {"id": "p1", "name": "First", "children": [path("target")]},
        {"id": "p2", "name": "Second", "children": [path("other")]}
    ]}))
    .unwrap();
    let mut s = EditorState::from_document(doc);
    s.set_single_selection(NodeId::new("target"));
    let original = s.doc.clone();
    assert!(gradient::open(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(update_endpoint_drag(&mut s, FREE_END));
    assert!(s.set_active_page(1));
    s.set_single_selection(NodeId::new("other"));
    assert!(endpoint_preview(&s).is_none());
    assert!(
        update_endpoint_drag(&mut s, [2.0, 2.0]),
        "discard stale capture"
    );
    assert!(!finish_endpoint_drag(&mut s));
    assert_eq!(s.doc, original);
    assert!(!s.history.can_undo());
}

#[test]
fn lock_and_same_id_replacement_discard_drafts_without_rolling_back_live_fields() {
    let mut s = fixture();
    assert!(gradient::open(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::Start, BASELINE));
    assert!(update_endpoint_drag(&mut s, PULLED_START));
    assert!(s.toggle_node_locked(&NodeId::new("target")));
    let locked = s.doc.clone();
    assert!(!endpoints_available(&s));
    assert!(endpoint_preview(&s).is_none());
    assert!(finish_endpoint_drag(&mut s));
    assert_eq!(s.doc, locked);
    assert!(!s.history.can_undo());
    assert!(!begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));

    let mut s = fixture();
    let original = s.doc.clone();
    assert!(gradient::open(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(update_endpoint_drag(&mut s, FREE_END));
    let mut replacement = original.clone();
    let node = find_node_mut(&mut replacement.children, &NodeId::new("target")).unwrap();
    fill_mut(node).angle = Some(180.0);
    s.replace_document_with_undo(replacement.clone());
    s.set_single_selection(NodeId::new("target"));
    assert!(!finish_endpoint_drag(&mut s));
    assert_eq!(s.doc, replacement);
    assert_eq!(s.history.past.len(), 1);
    assert!(s.undo());
    assert_eq!(
        s.doc, original,
        "replacement Undo cannot resurrect the held draft"
    );

    assert!(gradient::open(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(update_endpoint_drag(&mut s, FREE_END));
    let PenNode::Path(path) = target_mut(&mut s) else {
        unreachable!()
    };
    path.d = Some("M 0 0 L 68 0 L 34 22 Z".into());
    let replacement = s.doc.clone();
    assert!(finish_endpoint_drag(&mut s));
    assert_eq!(s.doc, replacement);
    assert!(!s.history.can_undo());
}

#[test]
fn newer_revision_wins_and_color_transactions_keep_their_existing_history() {
    let mut s = fixture();
    assert!(gradient::open(&mut s));
    assert!(gradient::begin_drag(&mut s, GradientDragKind::Position, 0));
    assert!(!begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(gradient::cancel_drag(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(update_endpoint_drag(&mut s, FREE_END));
    let other = find_node_mut(s.active_children_mut(), &NodeId::new("other")).unwrap();
    fill_mut(other).angle = Some(23.0);
    s.mark_document_changed();
    assert!(endpoint_preview(&s).is_none());
    assert!(finish_endpoint_drag(&mut s));
    assert_stored_endpoints(fill(s.selected_node().unwrap()), BASELINE);

    let before = s.doc.clone();
    assert!(gradient::commit_field(
        &mut s,
        GradientField::Hex(0),
        "163917"
    ));
    assert!(s.undo());
    assert_eq!(s.doc, before);
}

#[test]
fn legacy_and_non_primary_linear_fills_never_enter_the_endpoint_transaction() {
    let mut s = fixture();
    fill_mut(target_mut(&mut s)).box_geometry = None;
    let original = s.doc.clone();
    assert!(
        gradient::open(&mut s),
        "legacy color editor is still available"
    );
    assert!(!endpoints_available(&s));
    assert!(!begin_endpoint_drag(
        &mut s,
        LinearEndpoint::Start,
        BASELINE
    ));
    assert!(!update_endpoint_drag(&mut s, PULLED_START));
    assert!(!finish_endpoint_drag(&mut s));
    assert_eq!(s.doc, original);

    let mut s = fixture();
    let PenNode::Path(path) = target_mut(&mut s) else {
        unreachable!()
    };
    path.fill.as_mut().unwrap().swap(0, 1);
    assert!(!gradient::open(&mut s));
    assert!(!begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(!s.history.can_undo());
}

#[test]
fn normalized_endpoints_inherit_single_selection_path_and_collab_ownership() {
    let mut s = fixture();
    assert!(gradient::open(&mut s));
    s.toggle_selection(NodeId::new("other"));
    assert!(!endpoints_available(&s));
    assert!(!begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));

    let mut s = fixture();
    let fills = crate::fills::node_fills(s.selected_node().unwrap())
        .unwrap()
        .clone();
    let mut rectangle = rect("rectangle", "not a Path", 20.0, 98.0, 68.0, 22.0);
    *crate::fills::node_fills_mut(&mut rectangle).unwrap() = fills;
    s.active_children_mut().push(rectangle);
    s.set_single_selection(NodeId::new("rectangle"));
    assert!(gradient::open(&mut s));
    assert!(!endpoints_available(&s));
    assert!(!begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));

    let mut s = fixture();
    let original = s.doc.clone();
    assert!(gradient::open(&mut s));
    assert!(begin_endpoint_drag(&mut s, LinearEndpoint::End, BASELINE));
    assert!(update_endpoint_drag(&mut s, FREE_END));
    assert!(s.editor_ui.collab.set_authenticated_session(
        CollabConnectionPhase::Active,
        AuthenticatedCollabSession {
            session_name: "gradient sharing".into(),
            role: CollabUiRole::Editor,
            share_endpoint: None,
        },
        Vec::new(),
    ));
    assert!(!endpoints_available(&s));
    assert!(endpoint_preview(&s).is_none());
    assert!(finish_endpoint_drag(&mut s));
    assert_eq!(s.doc, original);
    assert!(!s.history.can_undo());
}
