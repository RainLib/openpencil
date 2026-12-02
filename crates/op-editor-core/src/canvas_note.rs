//! Editable canvas notes and their handoff to the professional agent composer.

use crate::{walkers::find_node, EditorState, NodeId};
use jian_ops_schema::node::{FrameNode, PenNode, TextContent, TextNode};
use serde_json::{json, Value};

pub const ROLE: &str = "canvas_note";
const BODY_ROLE: &str = "canvas_note_body";
pub const DEFAULT_COLOR: &str = "#FEE484";
pub const LEGACY_PROMPT_COLOR: &str = "#AEDEFF";
pub const INTRINSIC_RADIUS: f64 = 24.0;

/// Historical note entities have rounded paper even when no radius was authored.
pub fn has_intrinsic_radius(frame: &FrameNode) -> bool {
    frame.base.role.as_deref() == Some(ROLE) && frame.container.corner_radius.is_none()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteInstruction {
    pub source: NodeId,
    pub prompt: String,
    pub targets: Vec<NodeId>,
}

/// A regular frame and text child preserve editing, copying and history across hosts.
pub fn node_value(id: &str, body_id: &str, content: Value, color: &str) -> Value {
    json!({
        "id": id, "type": "frame", "role": ROLE, "name": "Note",
        "width": 400, "height": 219, "clipContent": true,
        "fill": [{"type":"solid", "color":color}], "layout": "vertical", "padding": 24,
        "children": [{
            "id": body_id, "type": "text", "role": BODY_ROLE, "name":"Note text",
            "width": "fill_container", "height":"fit_content", "textGrowth":"fixed-width",
            "content":content, "fontFamily":"Inter", "fontSize":15, "lineHeight":1.5,
            "fill":[{"type":"solid", "color":"#000000B3"}]
        }]
    })
}

pub fn body(note: &PenNode) -> Option<&TextNode> {
    let PenNode::Frame(frame) = note else {
        return None;
    };
    if frame.base.role.as_deref() != Some(ROLE) {
        return None;
    }
    frame
        .children
        .as_deref()?
        .iter()
        .find_map(|child| match child {
            PenNode::Text(text) if text.base.role.as_deref() == Some(BODY_ROLE) => Some(text),
            _ => None,
        })
}

impl EditorState {
    pub fn start_canvas_note_edit(&mut self, id: &NodeId) -> bool {
        let Some(text) = find_node(self.active_children(), id).and_then(body) else {
            return false;
        };
        let child_id = NodeId::new(text.base.id.clone());
        if !self.is_editable(id) || !self.start_text_edit(child_id) {
            return false;
        }
        self.set_single_selection(id.clone());
        true
    }

    /// Derive named frame targets again when a staged note is edited before sending.
    pub(crate) fn refresh_canvas_note_instruction(&mut self) {
        let Some(mut note) = self.chat.note_instruction.take() else {
            return;
        };
        let layers = self.chat.staged_layer_ids().unwrap_or_default();
        if !layers.contains(&note.source) {
            return;
        }
        let prompt = self.chat.input.effective_text().trim().to_owned();
        note.targets = named_frames(self.active_children(), &prompt);
        for id in layers {
            if id != note.source && !note.targets.contains(&id) {
                note.targets.push(id);
            }
        }
        note.prompt = prompt;
        self.chat.note_instruction = Some(note);
    }

    /// Returns whether the host can submit immediately. A busy provider keeps its
    /// active turn; an existing draft keeps its own tab, references and attachments.
    pub fn stage_selected_canvas_note(&mut self, now: u64) -> Option<bool> {
        if self.selection_count() != 1 {
            return None;
        }
        let note = body(self.selected_node()?)?;
        let prompt = match &note.content {
            TextContent::Plain(text) => text.trim().to_owned(),
            TextContent::Styled(segments) => segments
                .iter()
                .map(|s| s.text.as_str())
                .collect::<String>()
                .trim()
                .to_owned(),
        };
        if prompt.is_empty() {
            return None;
        }
        let busy = self
            .chat
            .tabs()
            .iter()
            .any(|tab| tab.has_streaming_turn() || tab.pending_send.is_some());
        if self.chat.has_streaming_turn()
            || self.chat.pending_send.is_some()
            || !self.chat.input.effective_text().trim().is_empty()
            || !self.chat.pending_attachments.is_empty()
            || self.chat.draft_context != Default::default()
            || self.chat.has_pinned_draft_layers()
        {
            self.chat.new_tab();
        }
        let targets = named_frames(self.active_children(), &prompt);
        self.chat.set_input_text(&prompt);
        self.chat.note_instruction = Some(NoteInstruction {
            source: self.selection.anchor.clone(),
            prompt,
            targets,
        });
        self.sync_chat_draft_layers(now);
        self.chat.focused = true;
        Some(!busy && self.chat.selected_model_entry().is_some())
    }
}

/// A quoted frame name (or ID) identifies a target unambiguously. Unnamed
/// instructions leave the canvas selection open for the agent to resolve.
fn named_frames(nodes: &[PenNode], prompt: &str) -> Vec<NodeId> {
    let mut names = Vec::new();
    let mut open = None;
    for (index, ch) in prompt.char_indices() {
        match open {
            Some((end, start)) if end == ch => {
                names.push(&prompt[start..index]);
                open = None;
            }
            None => {
                let end = match ch {
                    '"' => '"',
                    '`' => '`',
                    '“' => '”',
                    _ => continue,
                };
                open = Some((end, index + ch.len_utf8()));
            }
            _ => {}
        }
    }
    if names.is_empty() {
        return Vec::new();
    }
    let mut matches = vec![Vec::<NodeId>::new(); names.len()];
    let mut stack = nodes.iter().collect::<Vec<_>>();
    while let Some(node) = stack.pop() {
        if let PenNode::Frame(frame) = node {
            if frame.base.role.as_deref() != Some(ROLE) {
                for (name, found) in names.iter().zip(&mut matches) {
                    if frame.base.id == *name || frame.base.name.as_deref() == Some(*name) {
                        found.push(NodeId::new(frame.base.id.clone()));
                    }
                }
            }
        }
        if let Some(children) = node.children_ref() {
            stack.extend(children);
        }
    }
    let mut targets = Vec::new();
    for mut found in matches {
        if found.len() == 1 && !targets.contains(&found[0]) {
            targets.push(found.pop().unwrap());
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentProvider, ChatMessage, ModelEntry, Tool};

    fn workspace() -> (EditorState, NodeId, u64) {
        let mut state = EditorState::new();
        state.editor_ui.home.hide();
        state.editor_ui.workspace.enter_professional();
        state.editor_ui.sidebar_open = false;
        state.chat.available_models = vec![ModelEntry::new(
            AgentProvider::CodexCli,
            "test",
            "Test model",
        )];
        let mut next = 10;
        let note = state
            .create_node_for_tool(Tool::Note, &mut next, 200., 150., 1., 1.)
            .unwrap();
        (state, note, next)
    }

    #[test]
    fn canvas_note_create_edit_copy_and_send_resolves_the_named_frame() {
        let (mut state, note, mut next) = workspace();
        let target: PenNode = serde_json::from_value(json!({
            "type": "frame", "id": "dashboard", "name": "dashboard-utility",
            "width": 300, "height": 200
        }))
        .unwrap();
        state.active_children_mut().push(target);
        assert_eq!(
            crate::preview_slideshow::active_page_boards(&state),
            ["dashboard"]
        );
        assert!(crate::host_drag_transitions::jump_to_deepest_text_edit(
            &mut state,
            std::slice::from_ref(&note)
        ));
        assert_eq!(state.selection.anchor, note);
        let prompt = "将用量表格放进 “dashboard-utility”";
        assert!(state.text_edit_insert(prompt, 50));
        assert!(state.text_edit_commit());
        assert!(state.copy_selected());
        let duplicate = state.paste_clipboard(&mut next, 12.).remove(0);
        let original_body = body(find_node(state.active_children(), &note).unwrap()).unwrap();
        let copied_body = body(find_node(state.active_children(), &duplicate).unwrap()).unwrap();
        assert_ne!(original_body.base.id, copied_body.base.id);
        assert_eq!(original_body.content, copied_body.content);
        state.set_single_selection(note.clone());
        assert_eq!(state.stage_selected_canvas_note(100), Some(true));
        assert_eq!(state.chat.staged_layer_ids(), Some(vec![note.clone()]));
        state.prepare_chat_composer_send(101);
        assert!(state.chat.begin_send());
        let turn = state.chat.take_pending_turn().unwrap();
        assert_eq!(turn.prompt, prompt);
        assert_eq!(turn.context.canvas_note_id.as_deref(), Some(note.as_str()));
        assert_eq!(
            state.chat.messages[0].context.canvas_note_id,
            turn.context.canvas_note_id
        );
        assert_eq!(turn.layer_targets, Some(vec![NodeId::new("dashboard")]));
        assert_eq!(state.selection.anchor, note);
        assert!(!state.editor_ui.sidebar_open);
    }

    #[test]
    fn editing_a_staged_note_retargets_the_named_frame_and_preserves_the_source() {
        let (mut state, note, _) = workspace();
        for id in ["one", "two"] {
            state.active_children_mut().push(
                serde_json::from_value(json!({
                    "type":"frame", "id":id, "width":200, "height":100
                }))
                .unwrap(),
            );
        }
        assert!(state.start_canvas_note_edit(&note));
        let original = r#"Update "one""#;
        state.text_edit_insert(original, 5);
        state.text_edit_commit();
        assert_eq!(state.stage_selected_canvas_note(6), Some(true));
        state.chat.move_draft_caret_to(0, false, 7);
        state.chat.move_draft_caret_to(original.len(), true, 8);
        let revised = r#"Update "two""#;
        assert!(state.chat.insert_input_text(revised, 9));
        state.prepare_chat_composer_send(10);
        assert!(state.chat.begin_send());
        let turn = state.chat.take_pending_turn().unwrap();
        assert_eq!(turn.prompt, revised);
        assert_eq!(turn.layer_targets, Some(vec![NodeId::new("two")]));
        assert_eq!(
            body(state.selected_node().unwrap()).unwrap().content,
            TextContent::Plain(original.into())
        );
    }

    #[test]
    fn canvas_note_preserves_a_draft_and_an_active_turn() {
        let (mut state, note, _) = workspace();
        assert!(state.start_canvas_note_edit(&note));
        state.text_edit_insert("Draw a usage chart", 10);
        state.text_edit_commit();
        state.chat.set_input_text("Unrelated draft");
        state.chat.messages.push(ChatMessage::assistant_streaming());
        assert_eq!(state.stage_selected_canvas_note(20), Some(false));
        assert_eq!(state.chat.tabs()[0].input.text(), "Unrelated draft");
        assert!(state.chat.tabs()[0].has_streaming_turn());
        assert_eq!(state.chat.input.text(), "Draw a usage chart");
        assert_eq!(state.chat.pending_send, None);
    }
}
