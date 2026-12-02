//! Incremental Codex text for drawing records. The terminal CLI reports a
//! completed message, while the app server exposes individual text deltas.
use crate::chat_runtime::{shared_runtime, BlockingRecvIter};
use crate::chat_spawn::{build_command, find_binary, runtime_path_for_binary};
use crate::chat_subprocess::SubprocessProvider;
use crate::chat_subprocess_quirks::{codex_child_env, codex_reasoning_effort, CODEX_TURN_TIMEOUT};
use crate::chat_subprocess_safety::{IsolatedTurn, EXIT_GRACE};
use op_ai::chat_provider::{ChatDelta, ChatProvider, ChatRequest, CliName, StopReason};
use op_process_io::LineStreamChild;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

pub struct CanvasCodexProvider;

impl ChatProvider for CanvasCodexProvider {
    fn provider_label(&self) -> &str {
        "Codex CLI"
    }
    fn supports_cancellable_send(&self) -> bool {
        true
    }
    fn send(&self, request: ChatRequest) -> Box<dyn Iterator<Item = ChatDelta> + Send> {
        self.send_cancellable(request, Arc::new(AtomicBool::new(false)))
    }
    fn send_cancellable(
        &self,
        request: ChatRequest,
        cancel: Arc<AtomicBool>,
    ) -> Box<dyn Iterator<Item = ChatDelta> + Send> {
        let (tx, rx) = mpsc::channel(64);
        shared_runtime().spawn(async move {
            let mut submitted = false;
            let exchange = stream(&request, &tx, &mut submitted);
            let result = tokio::select! {
                biased;
                _ = tx.closed() => return,
                _ = cancelled(&cancel) => Ok(StopReason::Aborted),
                result = tokio::time::timeout(CODEX_TURN_TIMEOUT, exchange) => result.unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "Codex drawing timed out"))),
            };
            if !submitted && result.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::Unsupported) {
                // Older CLIs still provide the original completed-message transport.
                // No model turn has been submitted, so a retry cannot repeat a write.
                tokio::task::spawn_blocking(move || {
                    if let Some(provider) = SubprocessProvider::for_cli_generation(CliName::Codex) {
                        for delta in provider.send_cancellable(request, cancel) {
                            if tx.blocking_send(delta).is_err() { break; }
                        }
                    }
                }).await.ok();
                return;
            }
            let stop_reason = match result {
                Ok(reason) => reason,
                Err(error) => {
                    let _ = tx.send(ChatDelta::Error(error.to_string())).await;
                    StopReason::Aborted
                }
            };
            let _ = tx.send(ChatDelta::Done { stop_reason }).await;
        });
        Box::new(BlockingRecvIter::new(rx))
    }
}

async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn request(
    child: &mut LineStreamChild,
    id: u8,
    method: &str,
    params: Value,
) -> io::Result<()> {
    child
        .feed(format!(
            "{}\n",
            json!({"id":id,"method":method,"params":params})
        ))
        .await
}

async fn stream(
    turn: &ChatRequest,
    tx: &mpsc::Sender<ChatDelta>,
    submitted: &mut bool,
) -> io::Result<StopReason> {
    let directory = IsolatedTurn::canvas_codex()?;
    let binary = find_binary("codex");
    let mut cmd = build_command(
        &binary,
        &["app-server".into(), "-c".into(), "mcp_servers={}".into()],
    );
    cmd.current_dir(directory.cwd())
        .env_clear()
        .envs(codex_child_env())
        .env("PATH", runtime_path_for_binary(Path::new(&binary)));
    let mut child = LineStreamChild::spawn_command(cmd)?;
    let stderr = child.take_stderr().map(|mut pipe| {
        tokio::spawn(async move { tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await })
    });
    let result = exchange(&mut child, directory.cwd(), turn, tx, submitted).await;
    // Stdio session lifetime owns the child process tree. On cancellation
    // LineStreamChild::drop also terminates a child waiting on an IPC reply.
    let _ = child.start_kill();
    let _ = tokio::time::timeout(EXIT_GRACE, child.wait()).await;
    if let Some(task) = stderr {
        task.abort();
    }
    result
}

async fn exchange(
    child: &mut LineStreamChild,
    cwd: &Path,
    turn: &ChatRequest,
    tx: &mpsc::Sender<ChatDelta>,
    submitted: &mut bool,
) -> io::Result<StopReason> {
    request(
        child,
        1,
        "initialize",
        json!({"clientInfo":{"name":"openpencil","version":env!("CARGO_PKG_VERSION")}}),
    )
    .await?;
    let mut thread_id = String::new();
    let mut active_turn = String::new();
    let mut text = Messages::default();
    loop {
        let line = child.next_line().await?.ok_or_else(|| {
            let kind = if *submitted {
                io::ErrorKind::UnexpectedEof
            } else {
                io::ErrorKind::Unsupported
            };
            io::Error::new(kind, "Codex closed the drawing session")
        })?;
        let event: Value = serde_json::from_str(&line).map_err(io::Error::other)?;
        if let Some(err) = event.get("error") {
            let kind = if !*submitted && matches!(err["code"].as_i64(), Some(-32601 | -32602)) {
                io::ErrorKind::Unsupported
            } else {
                io::ErrorKind::Other
            };
            return Err(io::Error::new(
                kind,
                err["message"]
                    .as_str()
                    .unwrap_or("Codex session error")
                    .to_owned(),
            ));
        }
        if event.get("method").is_none() {
            match event["id"].as_u64() {
                Some(1) => {
                    child.feed("{\"method\":\"initialized\"}\n").await?;
                    request(child, 2, "thread/start",json!({"cwd":cwd,"model":turn.model_id(),"sandbox":"read-only","approvalPolicy":"never","ephemeral":true,
                        "baseInstructions":turn.system_prompt, "config":{"web_search":"disabled","features":{"shell_tool":false,"apps":false,"plugins":false,"memories":false,"multi_agent":false}}})).await?;
                }
                Some(2) => {
                    thread_id = event
                        .pointer("/result/thread/id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::Unsupported,
                                "Codex did not open a drawing thread",
                            )
                        })?
                        .to_owned();
                    *submitted = true;
                    let effort =
                        codex_reasoning_effort(turn.thinking, turn.effort).unwrap_or("low");
                    request(
                        child,
                        3,
                        "turn/start",
                        json!({"threadId":thread_id,"effort":effort,
                        "input":[{"type":"text","text":turn.user_message,"text_elements":[]}]}),
                    )
                    .await?;
                }
                Some(3) => {
                    active_turn = event
                        .pointer("/result/turn/id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                }
                _ => {}
            }
            continue;
        }
        if event.get("id").is_some() {
            // Drawing records need no interactive action, approvals or extra tools.
            child.feed(format!("{}\n", json!({"id":event["id"],"error":{"code":-32601,"message":"Interactive requests are unavailable in a canvas drawing"}}))).await?;
            continue;
        }
        let p = &event["params"];
        if !*submitted || p["threadId"].as_str() != Some(thread_id.as_str()) {
            continue;
        }
        if !active_turn.is_empty() && p["turnId"].as_str().is_some_and(|id| id != active_turn) {
            continue;
        }
        match event["method"].as_str() {
            Some("item/agentMessage/delta" | "item/completed") => {
                if let Some(part) = text.consume(&event)? {
                    tx.send(ChatDelta::TextDelta(part)).await.map_err(|_| {
                        io::Error::new(io::ErrorKind::Interrupted, "Drawing cancelled")
                    })?;
                }
            }
            Some("turn/completed")
                if active_turn.is_empty() || p["turn"]["id"].as_str() == Some(&active_turn) =>
            {
                return match p["turn"]["status"].as_str() {
                    Some("completed") => Ok(StopReason::EndTurn),
                    Some("interrupted") => Ok(StopReason::Aborted),
                    _ => Err(io::Error::other(
                        p.pointer("/turn/error/message")
                            .and_then(Value::as_str)
                            .unwrap_or("The Codex drawing failed")
                            .to_owned(),
                    )),
                };
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Messages {
    chunks: HashMap<String, String>,
    total: usize,
}

impl Messages {
    fn consume(&mut self, event: &Value) -> io::Result<Option<String>> {
        let p = &event["params"];
        if event["method"] == "item/agentMessage/delta" {
            let (Some(id), Some(delta)) = (p["itemId"].as_str(), p["delta"].as_str()) else {
                return Err(io::Error::other("Incomplete Codex text delta"));
            };
            self.total = self.total.saturating_add(delta.len());
            if self.total > 192 * 1024 {
                return Err(io::Error::other("Codex drawing exceeded its size limit"));
            }
            self.chunks
                .entry(id.to_owned())
                .or_default()
                .push_str(delta);
            return Ok(Some(delta.to_owned()));
        }
        let item = &p["item"];
        if item["type"] != "agentMessage" {
            return Ok(None);
        }
        let (Some(id), Some(final_text)) = (item["id"].as_str(), item["text"].as_str()) else {
            return Err(io::Error::other("Incomplete Codex message"));
        };
        let existing = self.chunks.remove(id).unwrap_or_default();
        let tail = final_text
            .strip_prefix(&existing)
            .ok_or_else(|| io::Error::other("Codex revised an already streamed drawing record"))?;
        self.total = self.total.saturating_add(tail.len());
        if self.total > 192 * 1024 {
            return Err(io::Error::other("Codex drawing exceeded its size limit"));
        }
        // Each assistant item ends at a JSONL record boundary, even if the
        // provider omitted a terminal newline before beginning another item.
        let newline = if final_text.ends_with('\n') { "" } else { "\n" };
        Ok(Some(format!("{tail}{newline}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completed_item_forwards_only_unsent_suffix_and_boundary() {
        let mut messages = Messages::default();
        let part =
            json!({"method":"item/agentMessage/delta","params":{"itemId":"a","delta":"{One}"}});
        assert_eq!(messages.consume(&part).unwrap().as_deref(), Some("{One}"));
        let done = |id, text| json!({"method":"item/completed","params":{"item":{"type":"agentMessage","id":id,"text":text}}});
        assert_eq!(
            messages
                .consume(&done("a", "{One}\n{Two}"))
                .unwrap()
                .as_deref(),
            Some("\n{Two}\n")
        );
        assert_eq!(
            messages.consume(&done("b", "{Three}")).unwrap().as_deref(),
            Some("{Three}\n")
        );
        messages.consume(&part).unwrap();
        assert!(messages.consume(&done("a", "rewritten")).is_err());
    }
}
