//! Canvas chat presentation from acknowledged, editable document layers.

use std::time::{SystemTime, UNIX_EPOCH};

use jian_ops_schema::node::PenNode;
use op_editor_core::agent_indicators;
use op_editor_core::{
    ChatActivityStatus, ChatCompletion, ChatMessage, ChatRole, EditorCommand, Locale, PenNodeExt,
};
use op_orchestrator::{Progress, RunSummary};

use super::DesignSession;

#[derive(Default)]
pub(super) struct Placement {
    layers: Vec<(String, bool)>,
}

impl Placement {
    pub(super) fn from_command(command: &EditorCommand) -> Self {
        let mut placement = Self::default();
        placement.collect(command);
        placement
    }

    fn collect(&mut self, command: &EditorCommand) {
        match command {
            EditorCommand::InsertCanvasLayers {
                nodes, parent_id, ..
            } => {
                for node in nodes {
                    self.layers.push((
                        node.id_str().into(),
                        !parent_id.is_real() && matches!(node, PenNode::Frame(_)),
                    ));
                }
            }
            EditorCommand::Batch { commands } => {
                for command in commands {
                    self.collect(command);
                }
            }
            _ => {}
        }
    }

    pub(super) fn show(self, session: &DesignSession, now_ms: u64) {
        agent_indicators::queue_canvas_placements(session.indicator_epoch(), now_ms, self.layers);
    }
}

pub(super) fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

fn current_message(messages: &mut [ChatMessage]) -> Option<&mut ChatMessage> {
    messages.iter_mut().rev().find(|message| {
        message.role == ChatRole::Assistant
            && message.streaming
            && message.design_worker_group.is_none()
    })
}

pub(super) fn apply_progress(
    messages: &mut [ChatMessage],
    progress: &[Progress],
    locale: Locale,
) -> bool {
    let Some(message) = current_message(messages) else {
        return false;
    };
    let mut changed = false;
    for event in progress {
        if matches!(event, Progress::Planning) {
            changed |= super::upsert_activity(
                message,
                "__planning",
                op_i18n::translate(locale, "ai.designProgress.activity.planning"),
                ChatActivityStatus::Running,
                None,
            );
        } else {
            changed |= super::remove_activity(message, "__planning");
            changed |= super::apply_progress(message, std::slice::from_ref(event), locale);
        }
    }
    changed
}

pub(super) fn finish(messages: &mut [ChatMessage], summary: &RunSummary, locale: Locale) -> bool {
    let Some(message) = current_message(messages) else {
        return false;
    };
    message.completion = Some(ChatCompletion {
        succeeded: summary.subtasks.len() as u32,
        failed: 0,
        nodes: summary.total_nodes as u32,
    });
    super::append_narration(message, &super::element_count(locale, summary.total_nodes));
    message.streaming = false;
    true
}

#[cfg(test)]
#[path = "design_session_canvas_tests.rs"]
mod tests;
