use super::*;
use op_editor_core::{walkers::find_node_mut, NodeId as OpId};

const SOURCE: &str =
    include_str!("../../../../../docs/testing/fixtures/editor-open-path-alignment.op");

fn state(id: &str) -> EditorState {
    let mut state =
        EditorState::from_document(op_pen_loader::load_canonical(SOURCE).unwrap().value);
    state.editor_ui.home.hide();
    state.set_single_selection(OpId::new(id));
    state
}

#[test]
fn reference_parent_and_editability_only_enable_the_real_action() {
    let mut state = state("r71-root");
    assert!(!for_selection(&state).unwrap().enabled);
    state.set_single_selection(OpId::new("r56-path"));
    assert!(for_selection(&state).unwrap().enabled);
    let id = state.selection.anchor.clone();
    find_node_mut(state.active_children_mut(), &id)
        .unwrap()
        .base_mut()
        .locked = Some(true);
    assert!(!for_selection(&state).unwrap().enabled);
}

#[test]
fn no_layout_migration_for_line_multi_curve_or_non_horizontal_path() {
    let mut state = state("r56-line");
    assert!(for_selection(&state).is_none());
    state.toggle_selection(OpId::new("r56-path"));
    assert!(for_selection(&state).is_none());
    let id = OpId::new("r56-path");
    state.set_single_selection(id.clone());
    for d in [
        "M0 0 L100 20",
        "M0 0 L50 0 L100 0",
        "M0 0 Q80 0 100 0",
        "M0 0 L100 0Z",
    ] {
        let PenNode::Path(path) = find_node_mut(state.active_children_mut(), &id).unwrap() else {
            panic!()
        };
        path.d = Some(d.into());
        assert!(for_selection(&state).is_none());
    }
}

#[test]
fn alignment_does_not_depend_on_a_drawable_cap_and_focus_cannot_leak_to_another_selection() {
    let mut state = state("r56-path");
    let id = state.selection.anchor.clone();
    let PenNode::Path(path) = find_node_mut(state.active_children_mut(), &id).unwrap() else {
        panic!()
    };
    path.stroke = None;
    assert!(for_selection(&state).unwrap().enabled);
    alignment_input::remember_focus(&mut state, AlignAction::Left);
    assert_eq!(
        for_selection(&state).unwrap().focus,
        Some(AlignAction::Left)
    );
    state.set_single_selection(OpId::new("r71-root"));
    state.set_single_selection(id);
    assert!(for_selection(&state).unwrap().focus.is_none());
}

#[test]
fn pen_tool_flat_path_has_a_disabled_alignment_strip_at_the_root() {
    let mut state = state("r71-root");
    let id = state.start_pen_path(&mut 1, (14.0, 18.0)).unwrap();
    assert!(state.add_pen_point((152.0, 18.0)));
    assert!(state.finish_pen_path());
    assert_eq!(state.selected_node().unwrap().height_px(), Some(0.0));
    assert_eq!(state.selection.anchor, id);
    assert!(!for_selection(&state).unwrap().enabled);
}
