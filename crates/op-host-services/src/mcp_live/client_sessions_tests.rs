use super::super::*;
use jian_ops_schema::node::PenNode;
use op_editor_core::PenNodeExt;
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Instant;

fn send_http(port: u16, method: &str, session: Option<&str>, message: &str) -> String {
    let mut peer = TcpStream::connect(("127.0.0.1", port)).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let header = session
        .map(|id| format!("Mcp-Session-Id: {id}\r\n"))
        .unwrap_or_default();
    write!(peer, "{method} /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{header}Content-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{message}", message.len()).unwrap();
    let mut response = String::new();
    peer.read_to_string(&mut response).unwrap();
    response
}

fn connect(port: u16, name: &str) -> String {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-03-26","clientInfo":{"name":name,"version":"1"},"capabilities":{}
    }});
    let response = send_http(port, "POST", None, &request.to_string());
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(serde_json::from_str::<serde_json::Value>(body).unwrap()["result"].is_object());
    headers
        .lines()
        .find_map(|line| line.strip_prefix("mcp-session-id: "))
        .unwrap()
        .to_owned()
}

fn add_frame(port: u16, id: Option<&str>, frame: &str) {
    // A completed, non-empty design is retained even when the next user
    // claims an empty placeholder frame through the root replacement policy.
    let ops = format!(
        r#"frame=I(null,{{"type":"frame","name":"{frame}","width":220,"height":120}})
I(frame,{{"type":"text","content":"Ready"}})"#
    );
    let request = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
        "name":"batch_design","arguments":{"operations":ops}
    }});
    let response = send_http(port, "POST", id, &request.to_string());
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    if let Some(id) = id {
        assert!(response.contains(&format!("mcp-session-id: {id}\r\n")));
    }
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert!(
        body.get("result").is_some() && body["result"]["isError"] != true,
        "{body}"
    );
}

#[test]
fn independent_http_clients_attribute_real_canvas_writes_to_their_own_agents() {
    let (wake_tx, wake_rx) = mpsc::channel();
    let (seen_tx, seen_rx) = mpsc::channel();
    let mut server = McpLiveServer::start_with_wake(0, move || {
        let _ = wake_tx.send(());
    })
    .unwrap();
    let port = server.port();
    let worker = thread::spawn(move || {
        let codex = connect(port, "Codex");
        let claude = connect(port, "Claude Code");
        assert_ne!(codex, claude);
        // Codex writes after Claude has already initialized. Then both act.
        add_frame(port, Some(&codex), "Codex frame");
        seen_rx.recv_timeout(Duration::from_secs(4)).unwrap();
        add_frame(port, Some(&claude), "Claude frame");
        seen_rx.recv_timeout(Duration::from_secs(4)).unwrap();
        add_frame(port, None, "Legacy frame");
        seen_rx.recv_timeout(Duration::from_secs(4)).unwrap();
        assert!(send_http(port, "DELETE", Some(&codex), "").starts_with("HTTP/1.1 204"));
        let ping = r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#;
        assert!(send_http(port, "POST", Some(&codex), ping).starts_with("HTTP/1.1 404"));
    });
    let mut state = EditorState::new();
    let start = Instant::now();
    let deadline = start + Duration::from_secs(5);
    let mut authors = HashMap::new();
    while !worker.is_finished() && Instant::now() < deadline {
        if wake_rx.recv_timeout(Duration::from_millis(10)).is_ok() {
            let now_ms = start.elapsed().as_millis() as u64;
            server.pump_at(&mut state, now_ms);
            if let Some(cursor) = state.canvas_write_activity().and_then(|a| a.cursor(now_ms)) {
                if authors
                    .insert(cursor.target.clone(), cursor.name.clone())
                    .is_none()
                {
                    let _ = seen_tx.send(());
                }
            }
        }
    }
    assert!(
        worker.is_finished(),
        "MCP requests did not reach the canvas"
    );
    worker.join().unwrap();
    fn layer_named<'a>(nodes: &'a [PenNode], name: &str) -> Option<&'a PenNode> {
        nodes.iter().find_map(|node| {
            if node.base().name.as_deref() == Some(name) {
                Some(node)
            } else {
                layer_named(node.children().map(Vec::as_slice).unwrap_or_default(), name)
            }
        })
    }
    for (layer, agent) in [
        ("Codex frame", "Codex"),
        ("Claude frame", "Claude Code"),
        ("Legacy frame", MCP_CLIENT_FALLBACK_NAME),
    ] {
        let node = layer_named(state.active_children(), layer)
            .unwrap_or_else(|| panic!("{layer} was not committed"));
        assert_eq!(authors[node.id_str()], agent);
        assert_eq!(node.children().unwrap().len(), 1);
    }
    server.stop();
}
