//! Direct creation of editable layers for standalone canvas chat turns.
//! Model output is drawing data, not a script or a tool call. The UI remains
//! the only writer and gives each complete drawing record one undo boundary.

use std::sync::mpsc::{self, Sender};
use std::thread;

use op_ai::chat_provider::{ChatDelta, ChatProvider, ChatRequest, StopReason};
use op_editor_core::EditorState;
use op_editor_host_core::design::{DesignDelta, DesignSession, RemoteDocSink};
use op_orchestrator::{
    AbortFlag, DocSink, OrchestratorError, Progress, RunSummary, SubtaskOutcome,
};

mod intent;
mod paint;
mod stage;

pub use intent::{requests_canvas_page, requests_native_layers};
use stage::{StageReader, MAX_OUTPUT_BYTES};

const DRAWING_PROTOCOL: &str = r##"You draw editable layers on the current OpenPencil canvas. Return newline-delimited JSON, one compact object per line. Each complete line is rendered immediately. Honor any explicit sequence of steps. Do not send Markdown, commentary, tool calls, scripts or files. Do not select, zoom, pan or change existing layers.

Format: {"layers":[{"key":"board","parent":null,"node":{"type":"frame","name":"Main Board","x":20,"y":30,"width":320,"height":220,"fill":"#284058","layout":"none"}}]}
Use a new short key per layer. Parent is null at page root, a key of an earlier layer, or the exact existing container id (prefix it with "id:" if it overlaps a key). A parent must be a frame or group. Do not invent a parent, substitute a different literal id, or retry a rejected write.
Supported node types: frame, group, rectangle, ellipse (also use for circles), polygon, text. Use name, numeric x/y, numeric width/height for shapes, and a hex fill string ("#RRGGBB" or "#RRGGBBAA", omit for no paint). Freeform frames use "layout":"none". Text has plain string content, optional fontFamily, numeric fontSize and numeric fontWeight. A polygon needs polygonCount. Optional numeric fields are opacity, rotation, and cornerRadius (frames and rectangles only). Positions inside containers are relative to the parent. Put overlapping siblings in back-to-front order. End after the last drawing record."##;

const LAYER_BRIEF: &str = "Create exactly the explicitly requested drawing. Put a new container on its own line, then draw its contents in logical steps. Do not add a screen, wrapping layers, images, extra UI or decoration.";

const PAGE_PROTOCOL: &str = r##"
Your first output is one standalone record for the top-level frame with the requested name, dimensions and background. Deliver it before composing the rest of the page. Continue with a short complete record for each section. Design within the frame's real dimensions. Set a visual hierarchy and a shared alignment grid. Translate the brief's subject into distinctive editable visual details. Cards should have a focal point, legible titles and spacing, and coherent variation across siblings. Keep requested labels verbatim. Build each card and action as a named frame with editable text. Measure lines within their available widths. Avoid decorative filler copy and unrelated controls. Freeform coordinates are local to the parent. Containers also support horizontal/vertical layout, numeric gap/padding, alignItems, justifyContent, and clipContent. For gradients, fill may be {"type":"linear_gradient","angle":90,"stops":[{"offset":0,"color":"#334455"},{"offset":1,"color":"#667788"}]} or radial_gradient with cx/cy/radius. Text supports textAlign, letterSpacing, and lineHeight.
"##;

pub fn start(
    provider: Box<dyn ChatProvider>,
    mut request: ChatRequest,
    initial_state: EditorState,
    document_epoch: u64,
) -> std::io::Result<DesignSession> {
    let page_brief = requests_canvas_page(
        request
            .user_message
            .split("\n\nExisting top-level containers")
            .next()
            .unwrap_or(&request.user_message),
    );
    request.system_prompt.push('\n');
    request.system_prompt.push_str(DRAWING_PROTOCOL);
    request.system_prompt.push('\n');
    request.system_prompt.push_str(if page_brief {
        PAGE_PROTOCOL
    } else {
        LAYER_BRIEF
    });
    let (delta_tx, delta_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let abort = AbortFlag::new();
    let worker_abort = abort.clone();
    let session = DesignSession::from_channels_with_epoch_and_abort(delta_rx, cmd_rx, 0, abort);
    thread::Builder::new()
        .name("chat-canvas-authoring".into())
        .spawn(move || {
            let mut sink = RemoteDocSink::new(cmd_tx, initial_state);
            let _ = delta_tx.send(DesignDelta::Progress(Progress::Planning));
            let deltas = provider.send_cancellable(request, worker_abort.shared_atomic());
            let outcome = write_layers(deltas, &mut sink, &worker_abort, &delta_tx);
            let _ = delta_tx.send(DesignDelta::Done(outcome));
        })?;
    Ok(session.with_canvas_authoring(document_epoch))
}

fn write_layers(
    deltas: impl IntoIterator<Item = ChatDelta>,
    sink: &mut dyn DocSink,
    abort: &AbortFlag,
    progress: &Sender<DesignDelta>,
) -> Result<RunSummary, OrchestratorError> {
    let mut buffer = String::new();
    let mut bytes = 0usize;
    let mut reader = StageReader::default();
    let mut outcomes = Vec::new();
    let mut ended = false;
    for delta in deltas {
        check_running(abort)?;
        match delta {
            ChatDelta::Thinking(_) => {}
            ChatDelta::TextDelta(chunk) => {
                bytes = bytes.saturating_add(chunk.len());
                if bytes > MAX_OUTPUT_BYTES {
                    return Err(failed("Canvas drawing output exceeded its size limit"));
                }
                buffer.push_str(&chunk);
                let mut consumed = 0;
                for line in buffer.split_inclusive('\n') {
                    if !line.ends_with('\n') {
                        break;
                    }
                    commit(line, &mut reader, sink, abort, progress, &mut outcomes)?;
                    consumed += line.len();
                }
                buffer.drain(..consumed);
            }
            ChatDelta::Done {
                stop_reason: StopReason::EndTurn,
            } => {
                ended = true;
                break;
            }
            ChatDelta::Done {
                stop_reason: StopReason::Aborted,
            } => {
                return Err(OrchestratorError::Aborted);
            }
            ChatDelta::Done { .. } => return Err(failed("Canvas drawing did not finish")),
            ChatDelta::Error(message) => return Err(failed(message)),
            ChatDelta::ToolUse { .. } => {
                return Err(failed("Expected drawing data, not a tool call"))
            }
        }
    }
    check_running(abort)?;
    if !ended {
        return Err(failed("Canvas drawing stream closed before completion"));
    }
    commit(&buffer, &mut reader, sink, abort, progress, &mut outcomes)?;
    if outcomes.is_empty() {
        return Err(OrchestratorError::NoContent);
    }
    Ok(RunSummary {
        root_frame_id: outcomes
            .first()
            .and_then(|first| first.inserted_root_ids.first())
            .cloned()
            .unwrap_or_default(),
        total_nodes: outcomes.iter().map(|outcome| outcome.node_count).sum(),
        subtasks: outcomes,
        unfilled_screens: Vec::new(),
        incomplete_subtask_failure: false,
    })
}

fn commit(
    line: &str,
    reader: &mut StageReader,
    sink: &mut dyn DocSink,
    abort: &AbortFlag,
    progress: &Sender<DesignDelta>,
    outcomes: &mut Vec<SubtaskOutcome>,
) -> Result<(), OrchestratorError> {
    check_running(abort)?;
    let Some(stage) = reader.prepare(line, sink.state()).map_err(failed)? else {
        return Ok(());
    };
    let id = format!("canvas-layer-step-{}", outcomes.len() + 1);
    let count = stage.bindings.len();
    let _ = progress.send(DesignDelta::Progress(Progress::SubtaskStarted {
        id: id.clone(),
        label: stage.label,
    }));
    if !sink.apply_if_running(stage.command, abort) {
        check_running(abort)?;
        let error = "Canvas drawing step was rejected by the editor";
        let _ = progress.send(DesignDelta::Progress(Progress::SubtaskFailed {
            id,
            error: error.to_owned(),
        }));
        return Err(failed(error));
    }
    reader.finish(stage.bindings);
    let _ = progress.send(DesignDelta::Progress(Progress::SubtaskDone {
        id: id.clone(),
        node_count: count,
    }));
    outcomes.push(SubtaskOutcome {
        id,
        node_count: count,
        error: None,
        inserted_root_ids: stage.ids,
        headline: None,
        subtask: None,
    });
    Ok(())
}

fn check_running(abort: &AbortFlag) -> Result<(), OrchestratorError> {
    if abort.is_set() {
        Err(OrchestratorError::Aborted)
    } else {
        Ok(())
    }
}

fn failed(message: impl Into<String>) -> OrchestratorError {
    OrchestratorError::AllFailed(message.into())
}

#[cfg(test)]
mod tests;
