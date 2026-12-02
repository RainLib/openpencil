#![cfg(feature = "gl-host")]

#[path = "common/selected_drag_replay.rs"]
mod selected_drag_replay;

#[test]
#[ignore = "requires OP_BROWSER_PAN_DOCUMENT pointing to a saved website import"]
fn replay_selected_canvas_pan_and_element_drag() {
    selected_drag_replay::replay(
        |document| {
            let loaded = jian_ops_schema::load_str(&document.to_string())
                .unwrap()
                .value;
            op_editor_core::EditorState::from_document(loaded)
        },
        |_| 0,
        false,
    );
}
