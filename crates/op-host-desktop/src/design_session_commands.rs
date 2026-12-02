//! Authoritative Desktop writer for background design requests.

use op_editor_host_core::design::{DesignCmdAck, DesignCmdOp};
use op_host_native::WidgetHostNative;
use op_host_services::design_session::fit_design_viewport_to_content;

use super::{canvas, lifecycle, DesignSession};

/// Drain every pending apply request from the in-flight design
/// session and execute it against the real `EditorState`. Each
/// request gets an ack containing a fresh state snapshot so the
/// worker's mirror reflects ID-remapping. Returns true when at least
/// one command applied (caller should mark redraw dirty).
pub fn pump_commands(
    host: &mut WidgetHostNative,
    current: &mut Option<DesignSession>,
    viewport_width: f32,
    viewport_height: f32,
) -> bool {
    let Some(session) = current.as_mut() else {
        return false;
    };
    if lifecycle::discard_stale_commands(session) {
        return false;
    }
    let direct = session.canvas_document_epoch().is_some();
    let now_ms = if direct { canvas::now_millis() } else { 0 };
    if session
        .canvas_document_epoch()
        .is_some_and(|epoch| epoch != host.document_epoch())
    {
        return false;
    }
    let reqs = session.drain_cmd_requests();
    if reqs.is_empty() {
        return false;
    }
    let mut any_applied = false;
    let mut any_rejected = false;
    for req in reqs {
        let target_page_index = req.target_page_id.as_deref().and_then(|page_id| {
            match host.editor_state().doc.pages.as_ref() {
                Some(pages) if !pages.is_empty() => pages
                    .iter()
                    .position(|page| page.id == page_id)
                    .or_else(|| {
                        if direct {
                            return None;
                        }
                        page_id
                            .parse::<usize>()
                            .ok()
                            .filter(|index| *index < pages.len())
                    }),
                _ if page_id == "0" => Some(0),
                _ => None,
            }
        });
        let original_page_index = host.editor_state().ui.active_page_index;
        let original_selection = host.editor_state().selection.clone();
        if let Some(target) = target_page_index {
            let state = host.editor_state_mut();
            state.ui.active_page_index = target;
            if target != original_page_index {
                state.clear_selection();
            }
        }
        let target_available = req.target_page_id.is_none() || target_page_index.is_some();
        let target_is_visible =
            req.target_page_id.is_none() || target_page_index == Some(original_page_index);
        let applied = match req.op {
            DesignCmdOp::Apply(cmd) => {
                if !target_available
                    || req
                        .member_abort
                        .as_ref()
                        .is_some_and(op_orchestrator::AbortFlag::is_set)
                {
                    false
                } else if !host.gate_collaboration_action(
                    op_editor_core::CollabGateAction::Document(
                        op_editor_core::CollabDocumentMutation::Unsupported(
                            op_editor_core::CollabUnsupportedFeature::BulkWrite,
                        ),
                    ),
                    op_editor_core::CollabEditSource::Ai,
                ) {
                    any_rejected = true;
                    false
                } else {
                    let state = host.editor_state_mut();
                    let presentation = (direct
                        && target_is_visible
                        && state.editor_ui.professional_canvas_visible())
                    .then(|| canvas::Placement::from_command(&cmd));
                    let applied = state.apply_canvas_authoring_command(cmd);
                    if applied {
                        if let Some(presentation) = presentation {
                            presentation.show(session, now_ms);
                        }
                    }
                    if applied && !direct && target_is_visible && state.editor_ui.workspace.visible
                    {
                        fit_design_viewport_to_content(state, viewport_width, viewport_height);
                    }
                    applied
                }
            }
            // TODO(host): wire into op-editor-core history batch mode
            // once available. Today undo-batch boundaries are no-ops so
            // each `EditorCommand::InsertSubtree` is its own undo step —
            // functionally correct, just finer-grained than ideal.
            DesignCmdOp::BeginUndoBatch | DesignCmdOp::EndUndoBatch => true,
        };
        // Only the authoritative UI editor owns undo and redo for these writes.
        let snapshot = op_editor_core::request_snapshot::design_snapshot(host.editor_state_mut());
        if target_page_index.is_some_and(|target| target != original_page_index) {
            let state = host.editor_state_mut();
            state.ui.active_page_index = original_page_index;
            state.selection = original_selection;
        }
        let ack = DesignCmdAck {
            applied,
            new_state: snapshot,
        };
        // If the ack fails to send, the worker already dropped its
        // receiver (e.g. turn aborted) — nothing to do here.
        let _ = req.ack.send(ack);
        if applied {
            any_applied = true;
        }
    }
    if any_applied {
        host.mark_editor_state_dirty();
    }
    any_applied || any_rejected
}
