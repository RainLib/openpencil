use super::*;
use crate::interaction_edit::{summarize_events, InteractionTrigger};

fn seed() -> Value {
    serde_json::from_str(include_str!(
        "../../../docs/testing/r141-prototype-canvas-reference/two-screen.op"
    ))
    .unwrap()
}

fn start(value: Value) -> EditorState {
    let mut state = EditorState::from_document(serde_json::from_value(value).unwrap());
    state.set_single_selection(NodeId::new("r141-go-b"));
    state
}

fn screens_marked() -> Value {
    let mut bare = seed();
    bare["pages"][0]["children"][0]["screen"] = json!("/");
    bare["pages"][1]["children"][0]["screen"] = json!("/b");
    bare
}

fn assert_wire(state: &EditorState, expected: Value) {
    let actual = events_map(state.selected_node().unwrap().events());
    assert_eq!(Value::Object(actual), expected);
}

fn hold(state: &mut EditorState) -> ScreenTarget {
    let captured = context(state).unwrap();
    let dest = captured.targets[0].clone();
    let pointer = &mut state.editor_ui.prototype_link;
    pointer.begin(captured, Point2D::new(40.0, 70.0));
    pointer.advance(Point2D::new(110.0, 40.0));
    dest
}

#[test]
fn fresh_link_reuses_registered_screens_and_has_exactly_one_undo() {
    let mut state = start(seed());
    assert!(context(&state).is_none());
    assert!(state.set_active_page(1));
    state.set_single_selection(NodeId::new("r141-screen-b"));
    assert!(state.mark_selected_frame_as_screen());
    assert!(state.set_active_page(0));
    state.set_single_selection(NodeId::new("r141-screen-a"));
    assert!(state.mark_selected_frame_as_screen());
    state.set_single_selection(NodeId::new("r141-go-b"));
    let before = state.doc.clone();
    let history = state.history.past.len();
    let revision = state.document_revision();
    let dest = hold(&mut state);
    assert_eq!(dest.route, "/b");
    assert_eq!(dest.page_id, "r141-page-b");
    assert_eq!(dest.frame_id, "r141-screen-b");
    assert_eq!(state.doc, before, "holding changes only transient preview");
    assert!(release(&mut state, Some(&dest)));
    assert_eq!(state.document_revision(), revision + 1);
    assert_eq!(state.history.past.len(), history + 1);
    assert_wire(&state, json!({"onTap":[{"push":"\"/b\""}]}));
    let summary = summarize_events(state.selected_node().unwrap().events());
    assert_eq!(summary[0].trigger, Some(InteractionTrigger::Tap));
    assert_eq!(summary[0].actions[0].param, "/b");
    assert_eq!(context(&state).unwrap().committed_target(), Some(0));
    let linked = state.doc.clone();
    let repeated = hold(&mut state);
    assert!(!release(&mut state, Some(&repeated)));
    assert_eq!(state.history.past.len(), history + 1);
    assert!(state.undo());
    assert_eq!(state.doc, before);
    assert_eq!(context(&state).unwrap().committed_target(), None);
    assert!(state.redo());
    assert_eq!(state.doc, linked);
    assert_eq!(state.selection.anchor.as_str(), "r141-go-b");
}

#[test]
fn retarget_preserves_verb_transition_and_all_other_events() {
    let mut doc = screens_marked();
    let original = json!({
        "onTap":[{"toast":"\"Saved\""}, {"replace":{"path":"'/'","transition":{"kind":"fade","durationMs":800},"options":{"keep":true}}}, {"toggle":"$app.hidden"}],
        "onHoverEnter":[{"delay":{"ms":12}}], "futureGesture":{"opaque":[1,2]}, "onPressStart":[]
    });
    doc["pages"][0]["children"][0]["children"][0]["events"] = original.clone();
    let mut state = start(doc);
    let old_state = state.doc.state.clone();
    let dest = hold(&mut state);
    assert!(release(&mut state, Some(&dest)));
    let mut expected = original;
    expected["onTap"][1]["replace"]["path"] = json!("\"/b\"");
    assert_wire(&state, expected);
    assert_eq!(
        state.doc.state, old_state,
        "never seed the unrelated toggle's state"
    );
    assert_eq!(state.history.past.len(), 1);
}

#[test]
fn unknown_and_ambiguous_tap_owners_do_not_produce_a_handle() {
    for events in [
        json!({"onTap":[{"toast":"\"x\""},{"delay":{"ms":10}}]}),
        json!({"onHoverEnter":[{"show":"x"}],"onFocus":[{"hide":"x"}]}),
        json!({"onTap":[{"push":"'/'"},{"replace":"'/b'"}]}),
        json!({"onTap":[{"push":"'/'"},{"pop":null}]}),
        json!({"onTap":[{"push":"$app.path"}]}),
    ] {
        let mut doc = screens_marked();
        doc["pages"][0]["children"][0]["children"][0]["events"] = events.clone();
        let mut state = start(doc);
        assert!(context(&state).is_none(), "{events}");
        assert_wire(&state, events);
        assert!(state.history.past.is_empty());
        assert!(!release(&mut state, None));
    }
}

#[test]
fn missing_ineligible_and_conflicting_screens_are_not_targets() {
    for key in ["locked", "visible"] {
        let mut doc = screens_marked();
        doc["pages"][1]["children"][0][key] = json!(key == "locked");
        assert!(context(&start(doc)).is_none());
    }
    let mut doc = screens_marked();
    doc["pages"][0]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "type":"frame","id":"other-b","screen":"/b","visible":false
        }));
    assert!(
        context(&start(doc)).is_none(),
        "hidden duplicate still mounts first"
    );
    let mut doc = screens_marked();
    doc["pages"][1]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "type":"frame","id":"r141-screen-b","screen":"/alias"
        }));
    assert!(
        context(&start(doc)).is_none(),
        "duplicate projected page identity"
    );
    let mut doc = screens_marked();
    doc["pages"][0]["children"][0]["locked"] = json!(true);
    assert!(
        context(&start(doc)).is_none(),
        "ancestor of source is locked"
    );
}

#[test]
fn invalid_cancelled_and_stale_releases_keep_geometry_history_and_redo() {
    let mut state = start(screens_marked());
    let before = state.doc.clone();
    let dest = hold(&mut state);
    let mut wrong = dest.clone();
    wrong.frame_id = "not-b".into();
    assert!(!release(&mut state, Some(&wrong)));
    let _ = hold(&mut state);
    assert!(!release(&mut state, None));
    let _ = hold(&mut state);
    assert!(state.editor_ui.prototype_link.cancel());
    assert!(state.editor_ui.prototype_link.captured());
    assert!(!release(&mut state, Some(&dest)));
    let _ = hold(&mut state);
    state.set_active_page(1);
    state.set_active_page(0);
    state.set_single_selection(NodeId::new("r141-go-b"));
    assert!(
        !release(&mut state, Some(&dest)),
        "a round trip cannot restore capture"
    );
    let _ = hold(&mut state);
    state.toggle_selection(NodeId::new("r141-screen-a"));
    state.set_single_selection(NodeId::new("r141-go-b"));
    assert!(!release(&mut state, Some(&dest)));
    assert_eq!(state.doc, before);
    assert!(!state.history.can_undo());
    let _ = hold(&mut state);
    state.mark_document_changed();
    assert!(
        !release(&mut state, Some(&dest)),
        "reject a revision mismatch"
    );
    let _ = hold(&mut state);
    assert!(release(&mut state, Some(&dest)));
    assert!(state.undo());
    let _ = hold(&mut state);
    assert!(!release(&mut state, Some(&wrong)));
    assert!(state.history.can_redo());
    assert_eq!(state.doc, before);
}
