//! Claude Desktop uses stdio for local integrations. Relay JSON-RPC to the live
//! editor so the client sees the same canvas and the same full or lean catalog.
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
use std::time::Duration;

const MAX_MESSAGE: usize = 32 * 1024 * 1024;

pub(super) fn run(endpoint: &str) -> Result<(), String> {
    let uri = reqwest::Url::parse(endpoint).map_err(|err| err.to_string())?;
    if uri.scheme() != "http"
        || uri.host_str() != Some("127.0.0.1")
        || uri.port().is_none()
        || !matches!(uri.path(), "/mcp" | "/mcp/lean")
        || uri.query().is_some()
        || uri.fragment().is_some()
        || !uri.username().is_empty()
        || uri.password().is_some()
    {
        return Err("Expected a local OpenPencil MCP endpoint.".into());
    }
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|err| err.to_string())?;
    serve(io::stdin().lock(), io::stdout().lock(), &client, uri).map_err(|err| err.to_string())
}

fn serve(
    mut input: impl BufRead,
    mut output: impl Write,
    client: &Client,
    uri: reqwest::Url,
) -> io::Result<()> {
    let mut session = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        let length = input
            .by_ref()
            .take(MAX_MESSAGE as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if length == 0 {
            return Ok(());
        }
        if length > MAX_MESSAGE {
            return Err(io::Error::other("MCP input exceeds 32 MiB"));
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let message: Value = match serde_json::from_slice(&line) {
            Ok(value) => value,
            Err(_) => {
                send(
                    &mut output,
                    &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Invalid JSON"}}),
                )?;
                continue;
            }
        };
        let id = message.get("id").cloned();
        match forward(client, &uri, &message, &mut session) {
            Ok(Some(reply)) if id.is_some() => send(&mut output, &reply)?,
            Err(message) if id.is_some() => send(
                &mut output,
                &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":message}}),
            )?,
            _ => {}
        }
    }
}
fn send(output: &mut impl Write, value: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *output, value)?;
    output.write_all(b"\n")?;
    output.flush()
}
fn forward(
    client: &Client,
    uri: &reqwest::Url,
    message: &Value,
    session: &mut Option<reqwest::header::HeaderValue>,
) -> Result<Option<Value>, String> {
    let mut request = client
        .post(uri.clone())
        .header("Accept", "application/json, text/event-stream")
        .json(message);
    if let Some(id) = session.as_ref() {
        request = request.header("Mcp-Session-Id", id.clone());
    }
    let response = request
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| err.to_string())?;
    if let Some(id) = response.headers().get("Mcp-Session-Id") {
        *session = Some(id.clone());
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_MESSAGE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    if bytes.len() > MAX_MESSAGE {
        return Err("OpenPencil reply exceeds 32 MiB".into());
    }
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return if message.get("id").is_none() {
            Ok(None)
        } else {
            Err("Empty reply from OpenPencil".into())
        };
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| e.to_string())
}
