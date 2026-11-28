use super::*;
use serde_json::{json, Value};

fn state(mixed: bool) -> EditorState {
    let second = if mixed {
        json!({"type":"text","id":"b","x":-65,"y":-52,"content":"R107 auto",
            "textGrowth":"auto","fontFamily":"Inter","fontSize":16,"letterSpacing":1})
    } else {
        json!({"type":"rectangle","id":"b","x":-65,"y":-52,"width":58,"height":40})
    };
    let doc = json!({"version":"1.1","children":[
        {"type":"rectangle","id":"a","x":-196,"y":-132,"width":100,"height":60,
         "cornerRadius":6,"stroke":{"thickness":2,"fill":[{"type":"solid","color":"#ffffff"}]}},
        second,
        {"type":"rectangle","id":"untouched","x":1024,"y":-500,"width":8,"height":9}
    ]});
    let mut s =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    s.editor_ui.home.hide();
    s.tool = Tool::Select;
    s.set_single_selection(NodeId::new("a"));
    s.toggle_selection(NodeId::new("b"));
    s
}

fn source(s: &EditorState, mixed: bool) -> Option<MoveSelection> {
    MoveSelection::capture(s, |id| {
        let node = s
            .active_children()
            .iter()
            .find(|n| n.id_str() == id.as_str())?;
        let mut b = crate::own_bounds(node);
        if mixed && id.as_str() == "b" {
            // Observed R107/R109 canvas geometry. The editor core must use
            // this injected box when there is no authored text W/H.
            b.w = 74.0;
            b.h = 19.0;
        }
        Some(b)
    })
}

fn resize(x: Option<MovingEdge>, y: Option<MovingEdge>) -> MoveOperation {
    MoveOperation::Resize { x, y }
}

fn shape(nodes: &[PenNode], index: usize) -> Value {
    serde_json::to_value(&nodes[index]).unwrap()
}

fn assert_pose(node: &Value, expected: [f64; 4]) {
    for (key, value) in ["x", "y", "width", "height"].into_iter().zip(expected) {
        assert!(
            (node[key].as_f64().unwrap() - value).abs() < 1e-8,
            "{key}: {node}"
        );
    }
}

#[test]
fn move_corner_uses_frozen_per_axis_geometry_and_commits_once() {
    use MovingEdge::Max;
    let mut s = state(false);
    let before = s.doc.clone();
    let captured = source(&s, false).unwrap();
    let original_revision = s.document_revision();
    let handle = resize(Some(Max), Some(Max));
    assert!(captured.prepare(&s, handle, (0.0, 0.0), false).is_none());
    let moved = captured.prepare(&s, handle, (60.0, 26.0), false).unwrap();
    let roots = captured.preview_roots(&s, &moved).unwrap();
    let a = shape(&roots, 0);
    assert_pose(&a, [-196.0, -132.0, 132.0, 73.0]);
    assert_pose(
        &shape(&roots, 1),
        [-23.4126984126984, -34.6666666666667, 76.0, 49.0],
    );
    assert_eq!(a["cornerRadius"], json!(6.0));
    assert_eq!(a["stroke"]["thickness"], json!(2.0));
    assert_eq!(roots[2], s.active_children()[2]);
    assert_eq!(s.doc, before);
    assert_eq!(s.document_revision(), original_revision);
    assert!(!s.history.can_undo());
    let constrained = captured.prepare(&s, handle, (60.0, 26.0), true).unwrap();
    let roots = captured.preview_roots(&s, &constrained).unwrap();
    assert_pose(&shape(&roots, 0), [-196.0, -132.0, 132.0, 79.0]);
    assert!(captured.commit(&mut s, constrained));
    assert_eq!(s.active_children(), roots.as_slice());
    assert_eq!(s.selection_count(), 2);
    assert!(s.undo());
    assert_eq!(s.doc, before);
    assert!(!s.history.can_undo());
}

#[test]
fn move_inward_corner_and_shift_edges_match_the_reference_anchors() {
    use MovingEdge::{Max, Min};
    let s = state(false);
    let plan = source(&s, false).unwrap();
    for (op, delta, shift, a, b) in [
        (
            resize(Some(Min), Some(Min)),
            (38.0, 24.0),
            false,
            [-158.0, -108.0, 80.0, 48.0],
            [-53.33862433862436, -44.0, 46.0, 32.0],
        ),
        (
            resize(Some(Max), Some(Max)),
            (-52.0, -29.0),
            true,
            [-196.0, -132.0, 76.0, 46.0],
            [-96.65833333333333, -71.33333333333334, 44.0, 30.0],
        ),
        (
            resize(Some(Max), None),
            (42.0, 11.0),
            true,
            [-196.0, -145.33333333333334, 122.0, 73.0],
            [-35.888888888888886, -47.55555555555556, 71.0, 49.0],
        ),
        (
            resize(None, Some(Min)),
            (12.0, -24.0),
            true,
            [-214.9, -156.0, 120.0, 72.0],
            [-57.7, -60.0, 70.0, 48.0],
        ),
    ] {
        let edit = plan.prepare(&s, op, delta, shift).unwrap();
        let nodes = plan.preview_roots(&s, &edit).unwrap();
        assert_pose(&shape(&nodes, 0), a);
        assert_pose(&shape(&nodes, 1), b);
    }
}

#[test]
fn move_text_sizing_changes_only_the_authored_axes_required_by_the_gesture() {
    use MovingEdge::Max;
    let s = state(true);
    let plan = source(&s, true).unwrap();
    assert_eq!(plan.bounds().w, 205.0);
    assert_eq!(plan.bounds().h, 99.0);
    for (op, delta, shift, sizing, w, h) in [
        (
            MoveOperation::Translate,
            (36.0, 26.0),
            true,
            "auto",
            None,
            None,
        ),
        (
            resize(Some(Max), None),
            (42.0, 11.0),
            false,
            "fixed-width",
            Some(89.0),
            None,
        ),
        (
            resize(None, Some(Max)),
            (13.0, 31.0),
            false,
            "fixed-width-height",
            Some(74.0),
            Some(25.0),
        ),
        (
            resize(Some(Max), Some(Max)),
            (60.0, 26.0),
            false,
            "fixed-width-height",
            Some(96.0),
            Some(24.0),
        ),
        (
            resize(Some(Max), Some(Max)),
            (60.0, 26.0),
            true,
            "fixed-width-height",
            Some(96.0),
            Some(25.0),
        ),
        (
            resize(Some(Max), None),
            (42.0, 11.0),
            true,
            "fixed-width-height",
            Some(89.0),
            Some(23.0),
        ),
    ] {
        let draft = plan.prepare(&s, op, delta, shift).unwrap();
        let roots = plan.preview_roots(&s, &draft).unwrap();
        let text = shape(&roots, 1);
        assert_eq!(text["textGrowth"], json!(sizing));
        assert_eq!(text.get("width").and_then(Value::as_f64), w);
        assert_eq!(text.get("height").and_then(Value::as_f64), h);
        assert_eq!(text["fontSize"], json!(16.0));
        assert_eq!(text["fontFamily"], json!("Inter"));
        assert_eq!(text["letterSpacing"], json!(1.0));
        assert_eq!(text["content"], json!("R107 auto"));
    }
}

#[test]
fn move_union_rejects_rotated_locked_hidden_protected_or_stale_sources() {
    for reject in [
        "rotation",
        "locked",
        "hidden",
        "protected",
        "comment",
        "scale",
    ] {
        let mut s = state(false);
        match reject {
            "rotation" => s.active_children_mut()[1].base_mut().rotation = Some(0.1),
            "locked" => s.active_children_mut()[1].base_mut().locked = Some(true),
            "hidden" => s.active_children_mut()[1].base_mut().visible = Some(false),
            "protected" => s.editor_ui.preserve_authored_geometry = true,
            "comment" => s.editor_ui.comments.mode = true,
            "scale" => s.tool = Tool::Scale,
            _ => unreachable!(),
        }
        assert!(source(&s, false).is_none(), "{reject}");
    }
    let mut s = state(false);
    let captured = source(&s, false).unwrap();
    let edit = captured
        .prepare(&s, MoveOperation::Translate, (20.0, 12.0), false)
        .unwrap();
    s.deselect_all();
    assert!(!captured.commit(&mut s, edit));
    assert!(!s.history.can_undo());
}

#[test]
fn held_escape_keeps_only_the_intentional_empty_selection_binding() {
    let mut s = state(false);
    let before = s.doc.clone();
    let revision = s.document_revision();
    let mut captured = source(&s, false).unwrap();
    assert!(captured.deselect_while_held(&mut s));
    assert!(captured.deselect_while_held(&mut s));
    assert!(s.selection.is_empty());
    assert_eq!(s.doc, before);
    assert_eq!(s.document_revision(), revision);
    assert!(!s.history.can_undo());
    let edit = captured
        .prepare(&s, MoveOperation::Translate, (60.0, 42.0), false)
        .unwrap();
    let roots = captured.preview_roots(&s, &edit).unwrap();
    assert_pose(&shape(&roots, 0), [-136.0, -90.0, 100.0, 60.0]);
    assert_pose(&shape(&roots, 1), [-5.0, -10.0, 58.0, 40.0]);
    assert!(captured.commit(&mut s, edit));
    assert!(s.selection.is_empty());
    assert!(s.undo());
    assert_eq!(s.doc, before);
    assert!(s.selection.is_empty());
    assert!(!s.history.can_undo());
}

#[test]
fn held_escape_does_not_authorize_stale_targets_or_another_selection() {
    for invalidation in ["selection", "tool", "geometry", "revision", "page"] {
        let mut s = state(false);
        let mut captured = source(&s, false).unwrap();
        assert!(captured.deselect_while_held(&mut s));
        let edit = captured
            .prepare(&s, MoveOperation::Translate, (60.0, 42.0), false)
            .unwrap();
        match invalidation {
            "selection" => s.set_single_selection(NodeId::new("untouched")),
            "tool" => s.tool = Tool::Scale,
            "geometry" => s.active_children_mut()[1].base_mut().x = Some(20.0),
            "revision" => s.mark_document_changed(),
            "page" => s.ui.active_page_index += 1,
            _ => unreachable!(),
        }
        assert!(!captured.current(&s), "{invalidation}");
        assert!(
            captured.preview_roots(&s, &edit).is_none(),
            "{invalidation}"
        );
        assert!(!captured.commit(&mut s, edit), "{invalidation}");
        assert!(!s.history.can_undo(), "{invalidation}");
    }
}
