use super::*;
use op_editor_core::NodeId;
use serde_json::{json, Value};

fn deck() -> Value {
    json!({
        "version": "1.0.0",
        "pages": [
            {"id": "left", "name": "Left", "children": [
                {"id": "a", "type": "rectangle", "width": 20, "height": 20},
                {"id": "b", "type": "rectangle", "width": 20, "height": 20}
            ]},
            {"id": "right", "name": "Right", "children": [
                {"id": "c", "type": "rectangle", "width": 20, "height": 20}
            ]}
        ]
    })
}

fn bound(path: &std::path::Path) -> WebCanvasState {
    let doc = serde_json::from_value(deck()).unwrap();
    let mut state =
        WebCanvasState::new_with_path(EditorState::from_document(doc), 0, Some(path.to_path_buf()));
    assert_eq!(
        apply_selection_sync(
            r#"{"activePageId":"left","selectedIds":["a","b"]}"#,
            &mut state,
        )
        .status,
        "200 OK",
    );
    state
}

fn push(state: &mut WebCanvasState, envelope: Value) -> WebReply {
    handle_web_canvas_request("POST", "/api/mcp/document", &envelope.to_string(), state)
}

fn ids(state: &WebCanvasState) -> Vec<&str> {
    state
        .editor
        .selection
        .set
        .iter()
        .map(NodeId::as_str)
        .collect()
}

#[test]
fn one_renderer_push_switches_page_before_mirroring_its_selection() {
    let mut state = bound(std::path::Path::new("synthetic.op"));
    let reply = apply_selection_sync(
        r#"{"activePageId":"right","selectedIds":["c"]}"#,
        &mut state,
    );
    assert_eq!(reply.status, "200 OK");
    assert_eq!(active_page_id(&state.editor), Some("right"));
    assert_eq!(ids(&state), ["c"]);
    assert_eq!(state.editor.selection.anchor.as_str(), "c");

    let reply = apply_selection_sync(
        r#"{"activePageId":"left","selectedIds":["b","a"]}"#,
        &mut state,
    );
    assert_eq!(reply.status, "200 OK");
    assert_eq!(active_page_id(&state.editor), Some("left"));
    assert_eq!(ids(&state), ["b", "a"]);
    assert_eq!(state.editor.selection.anchor.as_str(), "a");
    assert_eq!(state.version, 0, "mirroring is not a document edit");
}

#[test]
fn same_file_update_keeps_live_ids_and_anchor_in_the_current_page() {
    let mut state = bound(std::path::Path::new("synthetic.op"));
    let mut doc = deck();
    doc["pages"][0]["children"]
        .as_array_mut()
        .unwrap()
        .reverse();
    doc["pages"].as_array_mut().unwrap().reverse();
    let reply = push(
        &mut state,
        json!({"baseVersion":0,"document":doc,"fileBoundEdit":true,"activePageIndex":1}),
    );
    assert_eq!(reply.status, "200 OK");
    assert_eq!(state.version, 1);
    assert_eq!(active_page_id(&state.editor), Some("left"));
    assert_eq!(ids(&state), ["a", "b"], "selection order is not z-order");
    assert_eq!(state.editor.selection.anchor.as_str(), "b");

    let _ = doc["pages"][1]["children"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let reply = push(
        &mut state,
        json!({"baseVersion":1,"document":doc,"fileBoundEdit":true,"activePageIndex":1}),
    );
    assert_eq!(reply.status, "200 OK");
    assert_eq!(ids(&state), ["a"]);
    assert_eq!(state.editor.selection.anchor.as_str(), "a");

    let reply = push(
        &mut state,
        json!({"baseVersion":2,"document":doc,"fileBoundEdit":true,"activePageIndex":0}),
    );
    assert_eq!(reply.status, "200 OK");
    assert_eq!(active_page_id(&state.editor), Some("right"));
    assert!(ids(&state).is_empty());
    assert_eq!(state.editor.selection.anchor, NodeId::NONE);
}

#[test]
fn replacement_conflict_external_clear_and_non_file_modes_keep_their_contracts() {
    let path = std::path::Path::new("synthetic.op");
    let mut state = bound(path);
    let reply = push(
        &mut state,
        json!({"baseVersion":5,"document":deck(),"fileBoundEdit":true}),
    );
    assert_eq!(reply.status, "409 Conflict");
    assert_eq!(state.version, 0);
    assert_eq!(ids(&state), ["a", "b"]);
    let mut different = deck();
    different["name"] = "A different file with colliding IDs".into();
    let reply = push(&mut state, json!({"baseVersion":0,"document":different}));
    assert_eq!(reply.status, "200 OK");
    assert!(ids(&state).is_empty());

    let mut state = bound(path);
    let external = apply_selection_sync(r#"{"activePageId":"left","selectedIds":[]}"#, &mut state);
    assert_eq!(external.status, "200 OK");
    assert_eq!(state.version, 0);
    let reply = push(
        &mut state,
        json!({"baseVersion":0,"document":deck(),"fileBoundEdit":true}),
    );
    assert_eq!(reply.status, "200 OK");
    assert!(ids(&state).is_empty());

    // Neither a marker with no accepted version nor a marker without a
    // bound local path opts an unrelated replacement into preservation.
    for (mode, path, version) in [
        (ServeMode::Local, Some(path.to_path_buf()), Value::Null),
        (ServeMode::Local, None, json!(0)),
        (ServeMode::Online, Some(path.to_path_buf()), json!(0)),
    ] {
        let mut state = bound(std::path::Path::new("synthetic.op"));
        state.mode = mode;
        state.current_path = path;
        let reply = push(
            &mut state,
            json!({"baseVersion":version,"document":deck(),"fileBoundEdit":true}),
        );
        assert_eq!(reply.status, "200 OK");
        assert!(ids(&state).is_empty());
    }
}

fn bound_save_path() -> std::path::PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("op-bound-{}-{nonce}.op", std::process::id()))
}

#[test]
fn bound_save_keeps_only_live_selection_in_memory_not_on_disk() {
    let path = bound_save_path();
    let mut state = bound(&path);
    let mut doc = deck();
    doc["pages"][0]["children"].as_array_mut().unwrap().pop();
    let reply = handle_web_canvas_request(
        "POST",
        "/api/file/save",
        &json!({"baseVersion":0,"document":doc,"fileBoundEdit":true}).to_string(),
        &mut state,
    );
    let bytes = std::fs::read_to_string(&path);
    let reloaded = crate::mcp_serve::load_editor_state(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(reply.status, "200 OK", "{}", reply.body);
    assert_eq!(state.version, 1);
    assert_eq!(ids(&state), ["a"]);
    assert_eq!(state.editor.selection.anchor.as_str(), "a");
    let saved: Value = serde_json::from_str(&bytes.unwrap()).unwrap();
    assert!(saved.get("fileBoundEdit").is_none());
    assert!(saved.get("selectedIds").is_none());
    assert!(reloaded.unwrap().selection.is_empty());
}

#[test]
fn bound_save_roundtrips_placed_linear_geometry() {
    let path = bound_save_path();
    let mut state = bound(&path);
    let mut doc = deck();
    let fill = json!([{
        "type": "linear_gradient",
        "angle": 118.61045966596521_f64,
        "boxGeometry": {"center": [0.375, -0.3409090909090909], "length": 1.4238595552433713},
        "stops": [{"offset": 0.0, "color": "#08bb68"}, {"offset": 1.0, "color": "#d92bfc"}]
    }]);
    doc["pages"][0]["children"][0]["fill"] = fill.clone();
    let reply = handle_web_canvas_request(
        "POST",
        "/api/file/save",
        &json!({"baseVersion":0,"document":doc,"fileBoundEdit":true}).to_string(),
        &mut state,
    );
    let bytes = std::fs::read_to_string(&path);
    let reopened = crate::mcp_serve::load_editor_state(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(reply.status, "200 OK", "{}", reply.body);
    let bytes = bytes.unwrap();
    // The old best-effort reader wrote 118.6104596659652, one f64 step away.
    assert!(bytes.contains("118.61045966596521"));
    for state in [state.editor, reopened.unwrap()] {
        let roundtrip = serde_json::to_value(state.doc).unwrap();
        assert_eq!(roundtrip["pages"][0]["children"][0]["fill"], fill);
    }
}
