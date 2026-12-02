use std::fs;
use std::io;

use jian_ops_schema::node::PenNode;
use op_editor_core::editor_ui_state::left_assets::ComponentOrigin;
use op_editor_core::{walkers, NodeId};
use op_pen_loader::payload::linked_pen::linked_asset_libraries;
use serde_json::{json, Value};

use super::*;

const SOURCE: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/v.lib.pen");
const PRELINKED: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/consumer.pen");
const PLAIN: &str = r##"{
  "version": "2.26",
  "unknown": {"label": "\u00e9", "precision": 0.123456789012345678901},
  "children": [{"type":"rectangle","id":"canvas","width":300,"height":200,"fill":"#e0e0e0"}]
}
"##;

struct Fixture(PathBuf);

impl Fixture {
    fn new(consumer: &[u8]) -> Self {
        let root =
            std::env::temp_dir().join(format!("op-web-linked-{}", serve_options::random_token()));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("consumer.pen"), consumer).unwrap();
        fs::write(root.join("v.lib.pen"), SOURCE).unwrap();
        Self(root.canonicalize().unwrap())
    }

    fn file(&self) -> PathBuf {
        self.0.join("consumer.pen")
    }

    fn state(&self, mode: ServeMode) -> Mutex<WebCanvasState> {
        let (editor, binding) = load_bound_file(&self.file(), mode).unwrap();
        let mut state = WebCanvasState::new_with_path(editor, 3030, Some(self.file()));
        state.mode = mode;
        state.pen_binding = binding;
        Mutex::new(state)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Stream {
    request: io::Cursor<Vec<u8>>,
    reply: Vec<u8>,
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.request.read(buf)
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.reply.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn request_for(
    state: &Mutex<WebCanvasState>,
    host: &str,
    origin_header: &str,
    method: &str,
    path: &str,
    body: &Value,
) -> (u16, Value) {
    let mode = state.lock().unwrap().mode;
    let payload = if method == "GET" {
        String::new()
    } else {
        body.to_string()
    };
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{origin_header}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    );
    let mut stream = Stream {
        request: io::Cursor::new(request.into_bytes()),
        reply: vec![],
    };
    super::super::connection::serve_one_in_mode(&mut stream, state, &SseHub::default(), mode)
        .unwrap();
    let response = String::from_utf8(stream.reply).unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let code = head
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    (code, serde_json::from_str(body).unwrap())
}

fn request(state: &Mutex<WebCanvasState>, method: &str, path: &str, body: Value) -> (u16, Value) {
    request_for(
        state,
        "127.0.0.1:3030",
        "Origin: http://127.0.0.1:3030\r\n",
        method,
        path,
        &body,
    )
}

fn get_snapshot(state: &Mutex<WebCanvasState>) -> Value {
    let (status, body) = request(state, "GET", "/api/mcp/document", Value::Null);
    assert_eq!(status, 200);
    body
}

#[test]
fn managed_linked_projection_and_save_keep_consumer_source_separate() {
    let fixture = Fixture::new(PRELINKED);
    let state = fixture.state(ServeMode::Managed);
    let opening = get_snapshot(&state);
    assert!(opening["penFile"]["canvas"].is_object());
    assert!(opening["document"].get("imports").is_none());
    assert!(!opening["penFile"]
        .to_string()
        .contains(fixture.0.to_str().unwrap()));
    let mounted: LinkedPenCanvasSnapshot =
        serde_json::from_value(opening["penFile"]["canvas"].clone()).unwrap();
    let (canvas, saved) = mounted.mount().unwrap();
    let mut editor =
        EditorState::from_document(serde_json::from_value(opening["document"].clone()).unwrap());
    editor
        .editor_ui
        .left_assets
        .bind_linked(0, linked_asset_libraries(canvas.catalogue.libraries()));
    let instance = editor
        .insert_component_origin_at(
            &ComponentOrigin::Linked("v:card".into()),
            op_editor_core::render_backend::Point2D::new(260.0, 240.0),
        )
        .unwrap();
    let roots = &canvas
        .project_state(&editor, &saved)
        .0
        .unwrap()
        .paint_document()
        .pages
        .as_ref()
        .unwrap()[0]
        .children
        .clone();
    assert!(op_editor_core::fills::first_solid_fill_hex(
        walkers::find_node(roots, &instance).unwrap()
    )
    .is_some_and(|fill| fill.eq_ignore_ascii_case("#ddeeff")));
    assert!(
        matches!(editor.selected_node(), Some(PenNode::Ref(reference)) if reference.target == "v:card")
    );
    assert_eq!(fs::read(fixture.file()).unwrap(), PRELINKED);

    let envelope = |version: Value, approved| {
        json!({
            "document":editor.doc, "baseVersion":version, "fileBoundEdit":approved
        })
    };
    let original_version = opening["version"].clone();
    assert_eq!(
        request(
            &state,
            "POST",
            "/api/file/save",
            envelope(original_version.clone(), false)
        )
        .0,
        403
    );
    assert_eq!(
        request(&state, "POST", "/api/file/save", envelope(json!(99), true)).0,
        409
    );
    assert_eq!(fs::read(fixture.file()).unwrap(), PRELINKED);
    let (status, reply) = request(
        &state,
        "POST",
        "/api/file/save",
        envelope(original_version, true),
    );
    assert_eq!(
        (status, reply["fileName"].as_str()),
        (200, Some("consumer.pen"))
    );

    let written = fs::read(fixture.file()).unwrap();
    let disk: Value = serde_json::from_slice(&written).unwrap();
    let mut authored = disk.clone();
    let children = authored["children"][0]["children"].as_array_mut().unwrap();
    let inserted = children.remove(
        children
            .iter()
            .position(|row| row["id"] == instance.as_str())
            .unwrap(),
    );
    assert_eq!(inserted["ref"], "v:card");
    assert!(inserted.get("children").is_none());
    assert_eq!(
        authored,
        serde_json::from_slice::<Value>(PRELINKED).unwrap()
    );
    assert!(String::from_utf8(written.clone())
        .unwrap()
        .contains(r#"0.123456789012345678901, "label": "\u00e9""#));
    assert_eq!(fs::read(fixture.0.join("v.lib.pen")).unwrap(), SOURCE);

    let cold = fixture.state(ServeMode::Managed);
    let fresh = get_snapshot(&cold);
    let typed = serde_json::from_value(fresh["document"].clone()).unwrap();
    let editor = EditorState::from_document(typed);
    assert!(
        walkers::find_node(editor.active_children(), &NodeId::new(instance.as_str())).is_some()
    );
    assert_eq!(fs::read(fixture.file()).unwrap(), written);
    let external = [written.as_slice(), b"\n"].concat();
    fs::write(fixture.file(), &external).unwrap();
    assert_eq!(request(&cold, "POST", "/api/file/save", json!({
        "document": fresh["document"], "baseVersion": fresh["version"], "fileBoundEdit": true
    })).0, 409);
    assert_eq!(fs::read(fixture.file()).unwrap(), external);
}

#[test]
fn managed_capsule_is_not_a_public_document_field_or_unmanaged_write() {
    let fixture = Fixture::new(PRELINKED);
    let state = fixture.state(ServeMode::Managed);
    let (_, shadow) = request_for(
        &state,
        "project.invalid:3030",
        "",
        "GET",
        "/api/mcp/document",
        &Value::Null,
    );
    assert!(shadow.get("penFile").is_none());
    assert_eq!(
        request_for(
            &state,
            "127.0.0.1:3030",
            "Origin: https://outside.invalid\r\n",
            "POST",
            OPTIONS,
            &json!({"baseVersion":0})
        )
        .0,
        403
    );
    assert_eq!(
        request_for(
            &state,
            "project.invalid:3030",
            "",
            "POST",
            OPTIONS,
            &json!({"baseVersion":0})
        )
        .0,
        403
    );
    assert_eq!(
        request_for(
            &state,
            "project.invalid:3030",
            "",
            "POST",
            "/api/file/save",
            &json!({"baseVersion":0})
        )
        .0,
        403
    );
    let unmanaged = fixture.state(ServeMode::Local);
    let normal = get_snapshot(&unmanaged);
    assert!(normal.get("penFile").is_none());
    assert_eq!(
        request(&unmanaged, "POST", OPTIONS, json!({"baseVersion":0})).0,
        403
    );
    assert_eq!(
        request(
            &unmanaged,
            "POST",
            "/api/file/save",
            json!({
                "document": normal["document"], "baseVersion": 0, "fileBoundEdit": true
            })
        )
        .0,
        403
    );
    assert_eq!(fs::read(fixture.file()).unwrap(), PRELINKED);
    assert_eq!(
        request(&state, "POST", "/api/file/unbind", json!({})).0,
        200
    );
    assert!(get_snapshot(&state).get("penFile").is_none());
}

#[cfg(unix)]
#[test]
fn bounded_picker_stages_add_and_locate_then_persists_only_the_consumer() {
    let fixture = Fixture::new(PLAIN.as_bytes());
    let outside = Fixture::new(PLAIN.as_bytes());
    std::os::unix::fs::symlink(
        outside.0.join("v.lib.pen"),
        fixture.0.join("escape.lib.pen"),
    )
    .unwrap();
    fs::write(fixture.0.join("wrong.pen"), PLAIN).unwrap();
    let state = fixture.state(ServeMode::Managed);
    let opening = get_snapshot(&state);
    assert_eq!(opening["penFile"]["picker"], true);
    assert_eq!(opening["penFile"]["canvas"], Value::Null);
    let (status, choices) = request(&state, "POST", OPTIONS, json!({"baseVersion":0}));
    assert_eq!(status, 200);
    assert_eq!(choices["files"], json!(["v.lib.pen"]));
    let select = |index| {
        json!({
            "ticket":choices["ticket"], "baseVersion":0, "index":index, "document":opening["document"]
        })
    };
    assert_eq!(request(&state, "POST", STAGE, select(1)).0, 400);
    let mut no_path_request = select(0);
    no_path_request["path"] = json!(outside.0.join("v.lib.pen"));
    assert_eq!(request(&state, "POST", STAGE, no_path_request).0, 400);
    let (status, staged) = request(&state, "POST", STAGE, select(0));
    assert_eq!(status, 200);
    assert_eq!(staged["penFile"]["pendingSave"], true);
    assert_eq!(fs::read(fixture.file()).unwrap(), PLAIN.as_bytes());
    assert_eq!(request(&state, "POST", STAGE, select(0)).0, 409);
    assert_eq!(request(&state, "POST", "/api/file/save", json!({
        "document":opening["document"], "baseVersion":staged["version"], "fileBoundEdit":true
    })).0, 200);

    let first_disk = fs::read(fixture.file()).unwrap();
    let first: Value = serde_json::from_slice(&first_disk).unwrap();
    assert_eq!(first["imports"], json!({"lib":"v.lib.pen"}));
    fs::create_dir(fixture.0.join("moved")).unwrap();
    fs::rename(
        fixture.0.join("v.lib.pen"),
        fixture.0.join("moved/v.lib.pen"),
    )
    .unwrap();
    let cold = fixture.state(ServeMode::Managed);
    let missing = get_snapshot(&cold);
    let (status, choices) = request(
        &cold,
        "POST",
        OPTIONS,
        json!({"baseVersion":0,"missingAlias":"lib"}),
    );
    assert_eq!(status, 200);
    assert_eq!(choices["files"], json!(["moved/v.lib.pen"]));
    let (status, staged) = request(
        &cold,
        "POST",
        STAGE,
        json!({
            "ticket":choices["ticket"], "baseVersion":0, "index":0, "document":missing["document"]
        }),
    );
    assert_eq!(status, 200);
    assert_eq!(fs::read(fixture.file()).unwrap(), first_disk);
    assert_eq!(request(&cold, "POST", "/api/file/save", json!({
        "document":missing["document"], "baseVersion":staged["version"], "fileBoundEdit":true
    })).0, 200);
    let repaired: Value = serde_json::from_slice(&fs::read(fixture.file()).unwrap()).unwrap();
    assert_eq!(repaired["imports"], json!({"lib":"moved/v.lib.pen"}));
    assert_eq!(first["children"], repaired["children"]);
    assert_eq!(fs::read(fixture.0.join("moved/v.lib.pen")).unwrap(), SOURCE);
    assert_eq!(fs::read(outside.0.join("v.lib.pen")).unwrap(), SOURCE);
}
