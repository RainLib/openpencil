//! Prompt-only SVG generation for an opt-in, loopback-bound daemon.

use std::net::IpAddr;
use std::sync::Mutex;

use op_editor_core::svg_generation_session::MAX_SVG_PROMPT_CHARS;
use serde::Deserialize;

use super::origin_guard::{is_loopback_web_host, parse_http_origin, same_url_origin};
use super::{ServeMode, WebCanvasState, WebReply};
use crate::mcp_serve::HttpRequest;
use crate::svg_generation::{generate_quiver_svg, SvgGenerationError};

const MAX_BODY_BYTES: usize = 64 * 1024;

pub(super) fn allows_operator_key(mode: ServeMode, bound: IpAddr) -> bool {
    mode == ServeMode::Local && bound.is_loopback()
}

pub(super) fn request_allowed(req: &HttpRequest, mode: ServeMode) -> bool {
    if mode != ServeMode::Local {
        return false;
    }
    let Some(host) = req
        .host
        .as_deref()
        .and_then(|h| parse_http_origin(&format!("http://{h}")))
    else {
        return false;
    };
    host.host_str().is_some_and(is_loopback_web_host)
        && req.origin.as_deref().is_none_or(|origin| {
            parse_http_origin(origin).is_some_and(|origin| same_url_origin(&origin, &host))
        })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    prompt: String,
}

fn parse_prompt(body: &str) -> Option<String> {
    if body.len() > MAX_BODY_BYTES {
        return None;
    }
    let input: Input = serde_json::from_str(body).ok()?;
    let prompt = input.prompt.trim();
    (!prompt.is_empty() && prompt.chars().nth(MAX_SVG_PROMPT_CHARS).is_none())
        .then(|| prompt.to_owned())
}

fn error(status: &'static str, code: &'static str) -> WebReply {
    WebReply {
        status,
        body: serde_json::json!({"ok":false, "error":code}).to_string(),
    }
}

fn generation_reply(result: Result<String, SvgGenerationError>) -> WebReply {
    match result {
        Ok(svg) => WebReply {
            status: "200 OK",
            body: serde_json::json!({"ok":true, "svg":svg}).to_string(),
        },
        Err(SvgGenerationError::RequestTimedOut) => {
            error("504 Gateway Timeout", "provider-timeout")
        }
        Err(_) => error("502 Bad Gateway", "provider-unavailable"),
    }
}

pub(super) fn serve(req: &HttpRequest, state: &Mutex<WebCanvasState>, mode: ServeMode) -> WebReply {
    if !request_allowed(req, mode) {
        return error("404 Not Found", "svg-unavailable");
    }
    let key = {
        let state = state.lock().unwrap_or_else(|p| p.into_inner());
        let Some(key) = state.quiver_svg_key.clone() else {
            return error("404 Not Found", "svg-unavailable");
        };
        if state.collab_session_is_active() {
            return error("409 Conflict", "collab-active");
        }
        key
    };
    let Some(prompt) = parse_prompt(&req.body) else {
        return error("400 Bad Request", "invalid-prompt");
    };
    let Some(_slot) = crate::web_image_search::ImageJobSlot::acquire() else {
        return error("429 Too Many Requests", "svg-busy");
    };
    generation_reply(crate::chat_runtime::block_on_anywhere(generate_quiver_svg(
        &key, &prompt,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(origin: Option<&str>, host: &str, body: &str) -> HttpRequest {
        HttpRequest {
            method: "POST".into(),
            path: op_editor_core::svg_generation_session::QUIVER_SVG_ROUTE.into(),
            body: body.into(),
            host: Some(host.into()),
            origin: origin.map(str::to_owned),
            token: None,
            content_type: Some("application/json".into()),
            authorization: None,
            cookie: None,
            mcp_session_id: None,
            query: None,
        }
    }

    #[test]
    fn only_a_local_loopback_daemon_can_publish_the_host_key() {
        let loopback = "127.0.0.1".parse().unwrap();
        assert!(allows_operator_key(ServeMode::Local, loopback));
        assert!(allows_operator_key(
            ServeMode::Local,
            "::1".parse().unwrap()
        ));
        assert!(!allows_operator_key(ServeMode::Managed, loopback));
        assert!(!allows_operator_key(ServeMode::Online, loopback));
        assert!(!allows_operator_key(
            ServeMode::Local,
            "0.0.0.0".parse().unwrap()
        ));
    }

    #[test]
    fn mode_origin_host_and_missing_key_never_dial_provider() {
        let local = "127.0.0.1:4319";
        let req = request(Some("http://127.0.0.1:4319"), local, r#"{"prompt":"test"}"#);
        assert!(request_allowed(&req, ServeMode::Local));
        assert!(!request_allowed(&req, ServeMode::Online));
        assert!(!request_allowed(&req, ServeMode::Managed));
        let state = Mutex::new(WebCanvasState::new(
            op_editor_core::EditorState::new(),
            4319,
        ));
        assert_eq!(
            serve(&req, &state, ServeMode::Local).status,
            "404 Not Found"
        );
        assert!(!request_allowed(
            &request(Some("http://127.0.0.1:4320"), local, ""),
            ServeMode::Local
        ));
        assert!(!request_allowed(
            &request(None, "http.example:443", ""),
            ServeMode::Local
        ));
    }

    #[test]
    fn prompt_only_contract_and_literal_svg_reply() {
        assert_eq!(
            parse_prompt(r#"{"prompt":"  bird  "}"#).as_deref(),
            Some("bird")
        );
        for bad in [
            r#"{"prompt":" "}"#,
            r#"{"prompt":"a","api_key":"not-accepted"}"#,
            r#"{"prompt":"a","endpoint":"http://loopback"}"#,
            r#"{"prompt":"a","model":"another"}"#,
        ] {
            assert!(parse_prompt(bad).is_none());
        }
        let oversized = serde_json::json!({"prompt":"画".repeat(MAX_SVG_PROMPT_CHARS + 1)});
        assert!(parse_prompt(&oversized.to_string()).is_none());
        let svg = r#"<svg><path d="M1 1L2 2"/></svg>"#;
        let response = generation_reply(Ok(svg.into()));
        assert_eq!(response.status, "200 OK");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&response.body).unwrap()["svg"],
            svg
        );
        let response = generation_reply(Err(SvgGenerationError::HttpStatus { status: 401 }));
        assert_eq!(response.status, "502 Bad Gateway");
        assert!(!response.body.contains("401"));
    }

    #[test]
    fn configured_loopback_wire_exposes_boolean_without_echoing_key_or_dialing() {
        let mut editor = WebCanvasState::new(op_editor_core::EditorState::new(), 4319);
        let synthetic = "synthetic-r121-key-never-used";
        editor.quiver_svg_key = Some(synthetic.into());
        let state = Mutex::new(editor);
        let hub = super::super::SseHub::default();
        let ctx = super::super::connection::ConnCtx {
            state: &state,
            hub: &hub,
            mode: ServeMode::Local,
            mcp_profile: crate::mcp_serve::tool_profile::McpAccessProfile::UNRESTRICTED,
            rest_identity: None,
            write_barrier: None,
        };
        let http = |req: &HttpRequest| {
            let mut response = std::io::Cursor::new(Vec::new());
            assert!(!super::super::connection::dispatch(&mut response, req, &ctx).unwrap());
            let wire = String::from_utf8(response.into_inner()).unwrap();
            assert!(!wire.contains(synthetic));
            wire
        };
        let mut req = request(None, "127.0.0.1:4319", "");
        req.method = "GET".into();
        req.path = "/api/mcp/server".into();
        assert!(http(&req).contains(r#""svgQuiver":true"#));
        req.origin = Some("https://example.invalid".into());
        assert!(http(&req).contains(r#""svgQuiver":false"#));

        req = request(None, "127.0.0.1:4319", r#"{"prompt":"","model":"ignored"}"#);
        assert!(http(&req).starts_with("HTTP/1.1 400 Bad Request"));
        req.content_type = Some("text/plain".into());
        assert!(http(&req).starts_with("HTTP/1.1 415 Unsupported Media Type"));
        req.origin = Some("null".into());
        assert!(http(&req).starts_with("HTTP/1.1 403 Forbidden"));
    }
}
