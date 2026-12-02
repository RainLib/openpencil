//! Live-MCP server tests. Split out of `mcp_live.rs` (inline `mod tests`)
//! to keep that file under the 800-line cap; still a child module of
//! `mcp_live`, so `super::` paths resolve unchanged.

use super::*;

#[test]
fn live_ping_response_carries_identity_mode_and_token() {
    let resp = live_ping_response("3", "abc-123");
    assert!(resp.contains(r#""server":"openpencil-mcp""#), "{resp}");
    assert!(resp.contains(r#""mode":"live""#), "{resp}");
    assert!(resp.contains(r#""token":"abc-123""#), "{resp}");
    assert!(resp.contains(r#""id":3"#), "{resp}");
}

#[test]
fn live_ping_result_is_spec_empty_apart_from_meta() {
    // The live server is the one third-party MCP clients attach to, so it
    // is the path that regressed in issue #199: a ping result must contain
    // NOTHING but `_meta` or strict validators (Gemini CLI's
    // `EmptyResultSchema.strict()`) mark the server disconnected. The
    // identity trio rides inside `_meta`.
    let resp = live_ping_response("3", "abc-123");
    let value: serde_json::Value = serde_json::from_str(&resp).expect("valid JSON");
    let result = value
        .get("result")
        .expect("has result")
        .as_object()
        .unwrap();
    assert_eq!(
        result.keys().collect::<Vec<_>>(),
        vec!["_meta"],
        "live ping result must contain only _meta: {resp}"
    );
    let meta = &result["_meta"];
    assert_eq!(
        meta.get("server").and_then(|v| v.as_str()),
        Some(crate::mcp_serve::MCP_SERVER_NAME)
    );
    assert_eq!(meta.get("mode").and_then(|v| v.as_str()), Some("live"));
    assert_eq!(meta.get("token").and_then(|v| v.as_str()), Some("abc-123"));
}

#[test]
fn make_live_token_is_nonempty_and_structured() {
    let token = make_live_token();
    assert!(token.contains('-'), "{token}");
    assert!(!token.starts_with('-') && !token.ends_with('-'), "{token}");
}

#[test]
fn snapshot_request_wakes_ui_event_loop_after_queueing() {
    let (req_tx, req_rx) = mpsc::channel();
    let wake_count = Arc::new(AtomicUsize::new(0));
    let wake_ui: UiWake = {
        let wake_count = Arc::clone(&wake_count);
        Arc::new(move || {
            wake_count.fetch_add(1, Ordering::AcqRel);
        })
    };

    let requester = thread::spawn(move || request_snapshot(&req_tx, &wake_ui));
    let request = req_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("snapshot request should be queued");
    let wake_deadline = std::time::Instant::now() + Duration::from_secs(1);
    while wake_count.load(Ordering::Acquire) == 0 && std::time::Instant::now() < wake_deadline {
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        wake_count.load(Ordering::Acquire),
        1,
        "queueing a UI request must wake winit instead of relying on idle polling"
    );
    let UiRequest::Snapshot { ack } = request else {
        panic!("expected snapshot request");
    };
    ack.send(EditorState::new()).expect("ack snapshot");
    requester
        .join()
        .expect("requester thread should not panic")
        .expect("snapshot request should complete");
}

#[test]
fn set_active_page_fast_path_sends_apply_without_full_snapshot() {
    let (req_tx, req_rx) = mpsc::channel();
    let wake_ui: UiWake = Arc::new(|| {});
    let line = r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"set_active_page","arguments":{"index":"1"}}}"#;

    let requester = thread::spawn(move || process_lightweight_live_tool(line, &req_tx, &wake_ui));
    let request = req_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("fast path should queue an apply request");
    let UiRequest::Apply {
        tool_name,
        cmd: EditorCommand::SetActivePage { index },
        ack,
        ..
    } = request
    else {
        panic!("set_active_page must not request a full EditorState snapshot");
    };
    assert_eq!(tool_name, "set_active_page");
    assert_eq!(index, 1);
    ack.send(ApplyAck { applied: true }).expect("ack apply");

    let response = requester
        .join()
        .expect("requester thread should not panic")
        .expect("fast dispatch should succeed")
        .expect("tool call should produce a response");
    assert!(response.contains(r#"\"wrote\":\"true\""#), "{response}");
}

#[test]
fn list_pages_fast_path_requests_only_page_metadata() {
    let (req_tx, req_rx) = mpsc::channel();
    let wake_ui: UiWake = Arc::new(|| {});
    let line = r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"list_pages","arguments":{}}}"#;

    let requester = thread::spawn(move || process_lightweight_live_tool(line, &req_tx, &wake_ui));
    let request = req_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("fast path should request page metadata");
    let UiRequest::ListPages { ack } = request else {
        panic!("list_pages must not request a full EditorState snapshot");
    };
    ack.send(op_mcp::ListPages {
        page_count: 70,
        active_page_index: 42,
        pages: vec![
            ("page-a".to_string(), "Intro".to_string()),
            ("page-b".to_string(), "Analysis".to_string()),
        ],
    })
    .expect("ack page metadata");

    let response = requester
        .join()
        .expect("requester thread should not panic")
        .expect("fast dispatch should succeed")
        .expect("tool call should produce a response");
    let result = crate::mcp_serve::tool_text(&response);
    let json: serde_json::Value = serde_json::from_str(&result).expect("list_pages result json");
    assert_eq!(json["pageCount"], 70);
    assert_eq!(json["activePageIndex"], 42);
    assert_eq!(json["pages"][1]["name"], "Analysis");
}

#[test]
fn pump_yields_after_ui_request_budget() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = McpLiveServer {
        port: 0,
        token: "test-token".to_string(),
        quit_flag: Arc::new(AtomicBool::new(false)),
        req_rx,
        stop_tx,
        pending_design_md: VecDeque::new(),
    };
    let mut state = EditorState::new();
    let mut acks = Vec::new();

    for index in 0..(UI_PUMP_REQUEST_BUDGET + 3) {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        req_tx
            .send(UiRequest::Apply {
                tool_name: "set_viewport".to_string(),
                client_name: None,
                cmd: EditorCommand::SetViewport {
                    pan_x: Some(index as i32),
                    pan_y: None,
                    zoom_percent: None,
                },
                ack: ack_tx,
            })
            .expect("queue apply request");
        acks.push(ack_rx);
    }

    let outcome = server.pump(&mut state);
    assert!(outcome.repaint);
    assert!(!outcome.layout_dirty);
    let acked = acks.iter().filter(|ack| ack.try_recv().is_ok()).count();
    assert_eq!(acked, UI_PUMP_REQUEST_BUDGET);
}

/// The UI pump renders queued screenshot requests off the live
/// state through the raster export pipeline — the scripted-channel
/// half of the live `debug_screenshot` roundtrip.
#[cfg(feature = "mcp-debug-tools")]
#[test]
fn pump_fulfills_screenshot_requests_off_the_live_state() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = McpLiveServer {
        port: 0,
        token: "test-token".to_string(),
        quit_flag: Arc::new(AtomicBool::new(false)),
        req_rx,
        stop_tx,
        pending_design_md: VecDeque::new(),
    };
    let mut state = EditorState::new();
    assert!(state.apply(EditorCommand::InsertNode {
        kind: "rect".into(),
        name: "Shot".into(),
        x: 5,
        y: 5,
        width: 20,
        height: 10,
        fill_hex: Some("#ff0000".into()),
        target_parent: op_editor_core::NodeId::NONE,
        page_id: None,
    }));

    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::Screenshot {
            spec: crate::export::screenshot::CaptureSpec {
                node_id: None,
                padding: 0.0,
                scale: 1.0,
            },
            ack: ack_tx,
        })
        .expect("queue screenshot request");
    let _ = server.pump(&mut state);
    let shot = ack_rx
        .try_recv()
        .expect("pump must ack the screenshot")
        .expect("capture must succeed for a filled rect");
    assert!(!shot.png_base64.is_empty());
    assert!(shot.actual_bounds.is_none(), "root capture has no bounds");
}

#[test]
fn pump_marks_layout_dirty_only_for_layout_affecting_commands() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = McpLiveServer {
        port: 0,
        token: "test-token".to_string(),
        quit_flag: Arc::new(AtomicBool::new(false)),
        req_rx,
        stop_tx,
        pending_design_md: VecDeque::new(),
    };
    let mut state = EditorState::new();
    state.selection.anchor = op_editor_core::NodeId::new("n1");
    state.selection.set = vec![op_editor_core::NodeId::new("n1")];

    let (selection_ack_tx, _selection_ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::Apply {
            tool_name: "clear_selection".to_string(),
            client_name: None,
            cmd: EditorCommand::ClearSelection,
            ack: selection_ack_tx,
        })
        .expect("queue selection request");
    let selection = server.pump(&mut state);
    assert!(selection.repaint);
    assert!(
        !selection.layout_dirty,
        "selection-only MCP commands must not rebuild layout"
    );

    let (insert_ack_tx, _insert_ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::Apply {
            tool_name: "insert_node".to_string(),
            client_name: None,
            cmd: EditorCommand::InsertNode {
                kind: "rect".to_string(),
                name: "Box".to_string(),
                x: 0,
                y: 0,
                width: 10,
                height: 10,
                fill_hex: None,
                target_parent: op_editor_core::NodeId::NONE,
                page_id: None,
            },
            ack: insert_ack_tx,
        })
        .expect("queue insert request");
    let insert = server.pump(&mut state);
    assert!(insert.repaint);
    assert!(
        insert.layout_dirty,
        "document-mutating MCP commands must rebuild layout"
    );
    assert!(
        !insert.document_replaced,
        "a plain Apply command is not a whole-document replace"
    );
}

#[test]
fn bundled_desktop_mcp_pump_allows_navigation_but_rejects_document_writes() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = McpLiveServer {
        port: 0,
        token: "test-token".into(),
        quit_flag: Arc::new(AtomicBool::new(false)),
        req_rx,
        stop_tx,
        pending_design_md: VecDeque::new(),
    };
    let mut state = EditorState::starter().into_bundled_library();
    let before = state.doc.clone();
    let (nav_tx, nav_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::Apply {
            tool_name: "set_viewport".into(),
            client_name: None,
            cmd: EditorCommand::SetViewport {
                pan_x: Some(42),
                pan_y: None,
                zoom_percent: None,
            },
            ack: nav_tx,
        })
        .unwrap();
    let (write_tx, write_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::Apply {
            tool_name: "insert_node".into(),
            client_name: None,
            cmd: EditorCommand::InsertNode {
                kind: "rect".into(),
                name: "Denied".into(),
                x: 0,
                y: 0,
                width: 10,
                height: 10,
                fill_hex: None,
                target_parent: op_editor_core::NodeId::NONE,
                page_id: None,
            },
            ack: write_tx,
        })
        .unwrap();
    let (replace_tx, replace_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::ReplaceDocument {
            doc: Box::new(EditorState::new().doc),
            editor_meta: op_pen_loader::EditorMeta::default(),
            ack: replace_tx,
        })
        .unwrap();
    let patch = crate::mcp_serve::parse_document_sync_request(
        r#"{"document":{"version":"1.0","children":[]},"preserveAuthoredGeometry":true,"metadataOnly":true}"#,
    )
    .unwrap()
    .view_patch();
    let (meta_tx, meta_rx) = mpsc::sync_channel(1);
    state.editor_ui.preserve_authored_geometry = false;
    req_tx
        .send(UiRequest::UpdateEditorMeta {
            patch,
            ack: meta_tx,
        })
        .unwrap();

    let result = server.pump(&mut state);
    assert!(!result.document_replaced && !result.layout_dirty);
    assert!(nav_rx.try_recv().unwrap().applied);
    assert!(!write_rx.try_recv().unwrap().applied);
    assert!(!replace_rx.try_recv().unwrap());
    assert!(!meta_rx.try_recv().unwrap());
    assert_eq!(state.viewport.pan_x, 42.0);
    assert!(!state.editor_ui.preserve_authored_geometry);
    assert_eq!(state.doc, before);
}

/// `ReplaceDocument` swaps in a whole new `EditorState` and resets
/// `document_revision()` back to 0 (see `EditorState::replace_document`).
/// Callers that key a cache off `document_revision()` (the desktop
/// host's image-search scan gate) need an explicit signal to
/// distinguish this from an ordinary revision-bumping `Apply`, since a
/// fresh document's revision can alias a previously-scanned one.
#[test]
fn pump_flags_document_replaced_only_for_replace_document_requests() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = McpLiveServer {
        port: 0,
        token: "test-token".to_string(),
        quit_flag: Arc::new(AtomicBool::new(false)),
        req_rx,
        stop_tx,
        pending_design_md: VecDeque::new(),
    };
    let mut state = EditorState::new();
    let replacement_doc = op_pen_loader::load_canonical(
            r#"{"version":"1.0","children":[],"pages":[{"id":"p1","name":"One","children":[]},{"id":"p2","name":"Two","children":[]}] }"#,
        )
        .expect("two-page replacement")
        .value;

    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::ReplaceDocument {
            doc: Box::new(replacement_doc),
            editor_meta: op_pen_loader::EditorMeta {
                active_page_index: 1,
                preserve_authored_geometry: true,
                scenario: Some(op_editor_core::scene_template_catalog::TemplateScene::Slides),
                work_family: None,
                pinned_style_guide: None,
                share_recipe: None,
                imported_from: None,
            },
            ack: ack_tx,
        })
        .expect("queue replace-document request");
    let outcome = server.pump(&mut state);
    assert!(ack_rx.try_recv().is_ok(), "replace must ack");
    assert!(outcome.repaint);
    assert!(outcome.layout_dirty);
    assert_eq!(state.ui.active_page_index, 1);
    assert!(state.editor_ui.preserve_authored_geometry);
    assert!(
        outcome.document_replaced,
        "ReplaceDocument must flag document_replaced"
    );

    let patch = crate::mcp_serve::parse_document_sync_request(
        r#"{"document":{"version":"1.0","children":[]},"activePageIndex":0,"preserveAuthoredGeometry":false,"metadataOnly":true}"#,
    )
    .expect("view update")
    .view_patch();
    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::UpdateEditorMeta { patch, ack: ack_tx })
        .expect("queue metadata-only request");
    let metadata = server.pump(&mut state);
    assert!(ack_rx.try_recv().is_ok(), "metadata update must ack");
    assert!(metadata.repaint);
    assert!(metadata.layout_dirty);
    assert!(!metadata.document_replaced);
    assert_eq!(state.ui.active_page_index, 0);
    assert!(!state.editor_ui.preserve_authored_geometry);
    assert_eq!(
        state.editor_ui.scenario,
        Some(op_editor_core::scene_template_catalog::TemplateScene::Slides)
    );
}

fn set_active_collaboration(state: &mut EditorState, role: op_editor_core::CollabUiRole) {
    assert!(state.editor_ui.collab.set_authenticated_session(
        op_editor_core::CollabConnectionPhase::Active,
        op_editor_core::AuthenticatedCollabSession {
            session_name: "Live session".to_string(),
            role,
            share_endpoint: None,
        },
        Vec::new(),
    ));
}

#[test]
fn pump_rejects_mcp_document_writes_during_active_collaboration() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = fresh_mcp_server(req_rx, stop_tx);
    let mut state = EditorState::new();
    set_active_collaboration(&mut state, op_editor_core::CollabUiRole::Owner);
    let before = state.doc.clone();

    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::Apply {
            tool_name: "insert_node".to_string(),
            client_name: None,
            cmd: EditorCommand::InsertNode {
                kind: "rect".to_string(),
                name: "Blocked".to_string(),
                x: 0,
                y: 0,
                width: 10,
                height: 10,
                fill_hex: None,
                target_parent: op_editor_core::NodeId::NONE,
                page_id: None,
            },
            ack: ack_tx,
        })
        .expect("queue MCP write");

    let outcome = server.pump(&mut state);
    assert!(!ack_rx.try_recv().expect("apply ack").applied);
    assert_eq!(state.doc, before);
    assert!(outcome.repaint);
    assert!(!outcome.layout_dirty);
    assert!(matches!(
        state.editor_ui.collab.notice.map(|notice| notice.kind),
        Some(op_editor_core::CollabNoticeKind::Reject(
            op_editor_core::CollabRejectUiCode::Unsupported
        ))
    ));
}

#[test]
fn pump_rejects_whole_document_sync_during_active_collaboration() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = fresh_mcp_server(req_rx, stop_tx);
    let mut state = EditorState::new();
    set_active_collaboration(&mut state, op_editor_core::CollabUiRole::Owner);
    let before = state.doc.clone();
    let replacement = op_pen_loader::load_canonical(
        r#"{"version":"1.0","children":[],"pages":[{"id":"new","name":"New","children":[]}]}"#,
    )
    .expect("replacement")
    .value;

    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::ReplaceDocument {
            doc: Box::new(replacement),
            editor_meta: op_pen_loader::EditorMeta::default(),
            ack: ack_tx,
        })
        .expect("queue whole-document sync");

    let outcome = server.pump(&mut state);
    assert!(!ack_rx.try_recv().expect("replace ack"));
    assert_eq!(state.doc, before);
    assert!(!outcome.document_replaced);
    assert!(!outcome.layout_dirty);
    assert!(matches!(
        state.editor_ui.collab.notice.map(|notice| notice.kind),
        Some(op_editor_core::CollabNoticeKind::UnsupportedEdit(
            op_editor_core::CollabUnsupportedFeature::ReplaceDocument
        ))
    ));
}

use jian_ops_schema::node::PenNode;
use op_editor_core::PenNodeExt;

fn fresh_mcp_server(req_rx: Receiver<UiRequest>, stop_tx: Sender<()>) -> McpLiveServer {
    McpLiveServer {
        port: 0,
        token: "test-token".to_string(),
        quit_flag: Arc::new(AtomicBool::new(false)),
        req_rx,
        stop_tx,
        pending_design_md: VecDeque::new(),
    }
}

fn send_write(
    req_tx: &Sender<UiRequest>,
    tool: &str,
    cmd: EditorCommand,
) -> mpsc::Receiver<ApplyAck> {
    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    req_tx
        .send(UiRequest::Apply {
            tool_name: tool.into(),
            client_name: Some(Arc::from("real-client")),
            cmd,
            ack: ack_tx,
        })
        .unwrap();
    ack_rx
}

fn rect(id: &str, name: &str) -> PenNode {
    serde_json::from_str(&format!(
        r#"{{"type":"rectangle","id":"{id}","name":"{name}","width":50,"height":50}}"#
    ))
    .unwrap()
}

#[test]
fn standalone_then_batch_writes_preserve_order_history_and_chat_epoch() {
    let _guard = op_editor_core::agent_indicators::test_guard();
    let epoch = op_editor_core::agent_indicators::begin();
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = fresh_mcp_server(req_rx, stop_tx);
    let mut state = EditorState::new();
    let view = state.viewport;
    let one = send_write(
        &req_tx,
        "insert_node",
        EditorCommand::InsertNode {
            kind: "frame".into(),
            name: "Root".into(),
            x: 100,
            y: 100,
            width: 300,
            height: 200,
            fill_hex: None,
            target_parent: op_editor_core::NodeId::NONE,
            page_id: None,
        },
    );
    assert!(server.pump_at(&mut state, 1000).layout_dirty);
    assert!(one.try_recv().unwrap().applied);
    let root = state.active_children()[0].id_str().to_owned();
    let activity = state.canvas_write_activity().unwrap();
    assert_eq!(activity.cursor(1000).unwrap().target, root);
    assert_eq!(activity.cursor(1000).unwrap().name, "real-client");

    let two = send_write(
        &req_tx,
        "batch_design",
        EditorCommand::InsertAuthoredSubtree {
            nodes: vec![rect("back", "Back"), rect("front", "Front")],
            parent_id: op_editor_core::NodeId::new(root.as_str()),
            page_id: None,
        },
    );
    assert!(server.pump_at(&mut state, 1140).layout_dirty);
    assert!(two.try_recv().unwrap().applied);

    let children = state.active_children()[0].children().unwrap();
    assert_eq!(
        children.iter().map(PenNodeExt::id_str).collect::<Vec<_>>(),
        ["back", "front"]
    );
    let activity = state.canvas_write_activity().unwrap();
    assert!(activity.highlight_progress(&root, 1140).is_some());
    assert_eq!(
        activity.content_opacity("back", 1230),
        activity.content_opacity("front", 1230)
    );
    assert_eq!(
        activity.cursor(1230).unwrap().from.as_deref(),
        Some(root.as_str())
    );
    assert_eq!(activity.cursor(1230).unwrap().target, "front");
    assert_eq!(
        op_editor_core::agent_indicators::active_epoch(),
        Some(epoch)
    );
    assert_eq!(state.viewport, view);
    assert!(state.undo());
    assert!(state.active_children()[0]
        .children()
        .is_none_or(|children| children.is_empty()));
    assert!(state.canvas_write_activity().is_none());
    assert!(state.undo());
    assert!(state.active_children().is_empty());
    assert!(state.redo());
    assert!(state.redo());
    assert!(state.canvas_write_activity().is_none());
    op_editor_core::agent_indicators::end_if_epoch(epoch);
}

#[test]
fn rejected_and_property_only_writes_do_not_create_presence() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = fresh_mcp_server(req_rx, stop_tx);
    let mut state = EditorState::new();
    let rejected = send_write(
        &req_tx,
        "batch_design",
        EditorCommand::InsertAuthoredSubtree {
            nodes: vec![rect("front", "Front")],
            parent_id: op_editor_core::NodeId::new("missing"),
            page_id: None,
        },
    );
    assert!(!server.pump_at(&mut state, 1000).repaint);
    assert!(!rejected.try_recv().unwrap().applied);
    assert!(state.canvas_write_activity().is_none());
    assert!(!state.history.can_undo());

    let viewport = send_write(
        &req_tx,
        "set_viewport",
        EditorCommand::SetViewport {
            pan_x: Some(123),
            pan_y: Some(456),
            zoom_percent: Some(100),
        },
    );
    server.pump_at(&mut state, 2000);
    assert!(viewport.try_recv().unwrap().applied);
    assert!(state.canvas_write_activity().is_none());
}
