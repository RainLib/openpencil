use crate::batch_program_test_support::{binding_id, call_operations, call_operations_best_effort};
use crate::{insert_node_snapshot, McpTool, ToolOutcome};
use op_editor_core::{EditorState, NodeId, PenNodeExt};
use std::collections::BTreeMap;

fn insert(state: &mut EditorState, args: &[(&str, &str)]) {
    let args = args
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect::<BTreeMap<_, _>>();
    let command = match insert_node_snapshot().call(&args) {
        ToolOutcome::OkWithCommand(_, command) => command,
        other => panic!("expected an insert command, got {other:?}"),
    };
    assert!(state.apply(command));
}

fn child_ids<'a>(state: &'a EditorState, parent: &str) -> Vec<&'a str> {
    op_editor_core::walkers::find_node(state.active_children(), &NodeId::new(parent))
        .unwrap()
        .children()
        .unwrap()
        .iter()
        .map(PenNodeExt::id_str)
        .collect()
}

#[test]
fn successive_writes_stack_above_freeform_siblings_and_undo_atomically() {
    let mut state = EditorState::new();
    insert(
        &mut state,
        &[
            ("kind", "frame"),
            ("name", "Board"),
            ("x", "0"),
            ("y", "0"),
            ("width", "480"),
            ("height", "300"),
        ],
    );
    insert(
        &mut state,
        &[
            ("kind", "rect"),
            ("name", "Back"),
            ("parent", "n1"),
            ("x", "0"),
            ("y", "0"),
            ("width", "150"),
            ("height", "150"),
        ],
    );
    let (reply, command) = call_operations(
        &state,
        r#"middle=I("n1", {"type":"rectangle","width":120,"height":120})
       front=I("n1", {"type":"ellipse","width":100,"height":100})"#,
    );
    let middle = binding_id(&reply, "middle");
    let front = binding_id(&reply, "front");
    assert!(state.apply(command.unwrap()));
    assert_eq!(
        child_ids(&state, "n1"),
        vec![front.as_str(), middle.as_str(), "n2"]
    );
    insert(
        &mut state,
        &[
            ("parent", "n1"),
            (
                "data",
                r#"{"type":"frame","width":40,"height":50,"children":[]}"#,
            ),
        ],
    );
    assert_eq!(
        child_ids(&state, "n1"),
        vec!["n5", front.as_str(), middle.as_str(), "n2"]
    );
    assert!(state.undo());
    assert!(state.undo());
    assert_eq!(child_ids(&state, "n1"), vec!["n2"]);
    assert!(state.redo());
    assert_eq!(
        child_ids(&state, "n1"),
        vec![front.as_str(), middle.as_str(), "n2"]
    );
}

#[test]
fn same_batch_freeform_stacks_but_auto_layout_and_internal_programs_keep_flow() {
    for (layout, best_effort, expected) in [
        ("none", false, ["Top", "Bottom", "Inline"]),
        ("horizontal", false, ["Inline", "Bottom", "Top"]),
        ("none", true, ["Inline", "Bottom", "Top"]),
    ] {
        let mut state = EditorState::new();
        let operations = format!(
            r#"parent=I(null, {{"type":"frame","layout":"{layout}","width":200,"height":200,"children":[{{"id":"inline","type":"rectangle","name":"Inline","width":100,"height":100}}]}})
        a=I(parent, {{"type":"rectangle","name":"Bottom","width":80,"height":80}})
        b=I(parent, {{"type":"ellipse","name":"Top","width":60,"height":60}})"#
        );
        let call = if best_effort {
            call_operations_best_effort
        } else {
            call_operations
        };
        let (_, command) = call(&state, &operations);
        assert!(state.apply(command.unwrap()));
        let names: Vec<_> = state.active_children()[0]
            .children()
            .unwrap()
            .iter()
            .map(|node| node.base().name.as_deref().unwrap())
            .collect();
        assert_eq!(names, expected, "{layout}, best_effort={best_effort}");
    }
}

#[test]
fn mixed_batch_respects_an_explicit_move_after_insert() {
    let mut state = EditorState::new();
    let (reply, command) = call_operations(
        &state,
        r#"parent=I(null, {"type":"frame","width":200,"height":200})
    a=I(parent, {"type":"rectangle","width":100,"height":100})
    b=I(parent, {"type":"ellipse","width":100,"height":100})
    M(a, parent, 0)"#,
    );
    assert!(state.apply(command.unwrap()));
    assert_eq!(
        child_ids(&state, &binding_id(&reply, "parent")),
        vec![binding_id(&reply, "a"), binding_id(&reply, "b")]
    );
    assert!(state.undo());
    assert!(state.active_children().is_empty());
}
