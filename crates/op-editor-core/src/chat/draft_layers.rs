//! Inline references for one chat draft. The platform text input contains only
//! authored UTF-8. Draft positions count those bytes and one unit per atom,
//! so either side of an atom can have the same underlying byte offset.

use super::{
    composer_mentions::ChatSkillRef, ChatAttachment, ChatState, Selection, TextInputState,
};
use crate::{EditorState, EmbedHost, NodeId, SelectionState};
use jian_core::text_input::{next_char_boundary, prev_char_boundary};
use std::collections::HashSet;
use std::sync::Arc;

const HISTORY_LIMIT: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftLayerAtom {
    pub offset: usize,
    pub ids: Vec<NodeId>,
    pub reference: Option<DraftReference>,
    live: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftReference {
    Skill(ChatSkillRef),
    Font(String),
    File(Arc<ChatAttachment>),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DraftLayers {
    generation: Option<u64>,
    observed_selection: Vec<NodeId>,
    seen: bool,
    inline: InlineSelection,
    undo: Vec<DraftSnapshot>,
    redo: Vec<DraftSnapshot>,
}

#[derive(Clone, Debug, Default)]
struct InlineSelection {
    atoms: Vec<DraftLayerAtom>,
    range: Selection,
}

#[derive(Clone, Debug)]
struct DraftSnapshot {
    text: String,
    inline: InlineSelection,
}

impl InlineSelection {
    fn plain_offset(&self, offset: usize) -> usize {
        offset - self.atoms.partition_point(|atom| atom.offset < offset)
    }

    // Return the earliest inline position at a byte offset, before any atoms
    // at that boundary. The other affinity is reached by stepping over them.
    fn before_atoms(&self, byte: usize) -> usize {
        let mut at = byte;
        for atom in &self.atoms {
            if atom.offset >= at {
                break;
            }
            at += 1;
        }
        at
    }

    fn clamp(&self, text: &str, offset: usize) -> usize {
        let offset = offset.min(text.len() + self.atoms.len());
        let byte = self.plain_offset(offset);
        offset - (byte - prev_char_boundary(text, byte))
    }

    fn step(&self, text: &str, caret: usize, forward: bool) -> usize {
        let byte = self.plain_offset(caret);
        if forward {
            if self.atoms.iter().any(|atom| atom.offset == caret) {
                caret + 1
            } else {
                caret + next_char_boundary(text, (byte + 1).min(text.len())) - byte
            }
        } else if caret == 0 {
            0
        } else if self.atoms.iter().any(|atom| atom.offset + 1 == caret) {
            caret - 1
        } else {
            caret - (byte - prev_char_boundary(text, byte - 1))
        }
    }

    fn sync_text_selection(&self, input: &mut TextInputState, now: u64) {
        input.set_caret(self.plain_offset(self.range.anchor), now);
        input.drag_to(self.plain_offset(self.range.focus), now);
    }

    fn replace_live(&mut self, text_len: usize, ids: &[NodeId]) {
        let old_end = text_len + self.atoms.len();
        let follows_end = self.range == Selection::caret(old_end);
        if self.atoms.last().is_some_and(|atom| atom.live) {
            self.atoms.pop();
        }
        let end = text_len + self.atoms.len();
        self.range.anchor = self.range.anchor.min(end);
        self.range.focus = self.range.focus.min(end);
        if !ids.is_empty() {
            self.atoms.push(DraftLayerAtom {
                offset: end,
                ids: ids.to_vec(),
                reference: None,
                live: true,
            });
            if follows_end {
                self.range = Selection::caret(end + 1);
            }
        }
    }

    fn insert_reference(&mut self, at: usize, reference: DraftReference) {
        let index = self.atoms.partition_point(|item| item.offset < at);
        for atom in &mut self.atoms[index..] {
            atom.offset += 1;
        }
        self.atoms.insert(
            index,
            DraftLayerAtom {
                offset: at,
                ids: Vec::new(),
                reference: Some(reference),
                live: false,
            },
        );
        self.range = Selection::caret(at + 1);
    }
}

impl ChatState {
    pub fn has_inline_layer_context(&self) -> bool {
        self.draft_layers.generation.is_some()
    }

    pub(crate) fn has_pinned_draft_layers(&self) -> bool {
        self.draft_layers.inline.atoms.iter().any(|atom| !atom.live)
    }

    pub fn draft_layer_atoms(&self) -> &[DraftLayerAtom] {
        &self.draft_layers.inline.atoms
    }

    pub fn staged_layer_ids(&self) -> Option<Vec<NodeId>> {
        self.has_inline_layer_context().then(|| {
            let mut seen = HashSet::new();
            self.draft_layer_atoms()
                .iter()
                .flat_map(|atom| atom.ids.iter())
                .filter(|id| seen.insert(*id))
                .cloned()
                .collect()
        })
    }

    pub fn draft_end(&self) -> usize {
        self.input.text().len() + self.draft_layer_atoms().len()
    }

    /// Positions for widget layout and hit-testing. Never pass these to an
    /// IME or use them as offsets into the plain text.
    pub fn draft_selection(&self) -> Selection {
        if self.has_inline_layer_context() {
            self.draft_layers.inline.range
        } else {
            self.input.selection()
        }
    }

    pub fn move_draft_caret_to(&mut self, offset: usize, extend: bool, now: u64) {
        if extend || offset != self.draft_selection().focus {
            self.close_mention_menu();
        }
        if self.has_inline_layer_context() {
            let inline = &mut self.draft_layers.inline;
            let focus = inline.clamp(self.input.text(), offset);
            inline.range = if extend {
                Selection {
                    anchor: inline.range.anchor,
                    focus,
                }
            } else {
                Selection::caret(focus)
            };
            inline.sync_text_selection(&mut self.input, now);
        } else if extend {
            self.input.drag_to(offset, now);
        } else {
            self.input.set_caret(offset, now);
        }
    }

    pub fn move_draft_caret(&mut self, forward: bool, extend: bool, now: u64) {
        let range = self.draft_selection();
        let next = if !extend && !range.is_collapsed() {
            let (start, end) = range.ordered();
            if forward {
                end
            } else {
                start
            }
        } else {
            self.draft_layers
                .inline
                .step(self.input.text(), range.focus, forward)
        };
        self.move_draft_caret_to(next, extend, now);
    }

    pub fn set_draft_preedit(&mut self, text: &str, start: usize, end: usize, now: u64) -> bool {
        if text.is_empty() {
            let changed = self.input.composition().is_some();
            self.input.clear_composition();
            if changed && self.has_inline_layer_context() {
                self.draft_layers
                    .inline
                    .sync_text_selection(&mut self.input, now);
            }
            return changed;
        }
        if self.has_inline_layer_context() && self.input.composition().is_none() {
            // Keep the author text and selected atoms intact until commit.
            let (a, b) = self.draft_layers.inline.range.ordered();
            let inline = &self.draft_layers.inline;
            self.input
                .set_composing_region(inline.plain_offset(a), inline.plain_offset(b));
        }
        self.input.set_composing_text(text, start, end, now);
        true
    }

    pub fn commit_draft_preedit(&mut self, text: &str, now: u64) -> bool {
        if text.is_empty() {
            return self.set_draft_preedit("", 0, 0, now);
        }
        let changed = if self.has_inline_layer_context() {
            let (start, end) = self.draft_selection().ordered();
            self.replace_draft_range(start, end, text, now)
        } else {
            self.input.commit_text(text, now);
            true
        };
        if changed {
            self.update_mention_after_insert(text);
        }
        changed
    }

    pub(super) fn splice_draft_selection(&mut self, text: &str, now: u64) -> bool {
        let (start, end) = self.draft_selection().ordered();
        self.replace_draft_range(start, end, text, now)
    }

    pub(super) fn backspace_draft(&mut self, now: u64) -> bool {
        let (start, end) = self.draft_selection().ordered();
        let from = if start == end {
            self.draft_layers
                .inline
                .step(self.input.text(), start, false)
        } else {
            start
        };
        self.replace_draft_range(from, end, "", now)
    }

    pub fn delete_forward_input(&mut self, now: u64) -> bool {
        self.close_mention_menu();
        if !self.has_inline_layer_context() {
            return self.delete_input_selection(now);
        }
        let (start, end) = self.draft_selection().ordered();
        let to = if start == end {
            self.draft_layers.inline.step(self.input.text(), end, true)
        } else {
            end
        };
        self.replace_draft_range(start, to, "", now)
    }

    fn replace_draft_range(&mut self, start: usize, end: usize, text: &str, now: u64) -> bool {
        if start == end && text.is_empty() {
            return false;
        }
        let before = self.draft_snapshot();
        let inline = &mut self.draft_layers.inline;
        let (a, b) = (inline.plain_offset(start), inline.plain_offset(end));
        self.input.clear_composition();
        self.input.replace_range(a, b, text, now);
        let mut removed_reference = false;
        inline.atoms.retain_mut(|atom| {
            if atom.offset < start {
                true
            } else if atom.offset >= end {
                atom.offset = atom.offset - (end - start) + text.len();
                true
            } else {
                removed_reference |= atom.reference.is_some();
                false
            }
        });
        inline.range = Selection::caret(start + text.len());
        let end = self.input.text().len() + inline.atoms.len();
        // Text after the live trailing reference makes it an authored atom.
        if let Some(last) = inline.atoms.last_mut() {
            last.live &= last.offset + 1 == end;
        }
        push_history(&mut self.draft_layers.undo, before);
        self.draft_layers.redo.clear();
        if removed_reference {
            self.sync_inline_references();
        }
        true
    }

    pub(super) fn replace_mention(
        &mut self,
        a: usize,
        b: usize,
        reference: Option<DraftReference>,
        now: u64,
    ) {
        if self.has_inline_layer_context() {
            let before = self.draft_snapshot();
            let layers = &mut self.draft_layers;
            let inline = &mut layers.inline;
            let at = a + inline
                .atoms
                .iter()
                .enumerate()
                .take_while(|(index, atom)| atom.offset - index <= a)
                .count();
            // Rebase each atom in plain-byte space. Even an atom inside the
            // token collapses onto the caret rather than being removed.
            for (index, atom) in inline.atoms.iter_mut().enumerate() {
                let byte = atom.offset - index;
                atom.offset = if byte > b {
                    byte - (b - a)
                } else {
                    byte.min(a)
                } + index;
            }
            self.input.replace_range(a, b, "", now);
            if let Some(reference) = reference {
                let mut removed = 0;
                let mut from_left = 0;
                if matches!(reference, DraftReference::Skill(_)) {
                    inline.atoms.retain_mut(|atom| {
                        if matches!(atom.reference, Some(DraftReference::Skill(_))) {
                            from_left += usize::from(atom.offset < at);
                            removed += 1;
                            false
                        } else {
                            atom.offset -= removed;
                            true
                        }
                    });
                }
                inline.insert_reference(at - from_left, reference);
            } else {
                inline.range = Selection::caret(at);
            }
            inline.sync_text_selection(&mut self.input, now);
            push_history(&mut layers.undo, before);
            layers.redo.clear();
            self.sync_inline_references();
            return;
        }
        self.input.replace_range(a, b, "", now);
    }

    fn draft_snapshot(&self) -> DraftSnapshot {
        DraftSnapshot {
            text: self.input.text().to_owned(),
            inline: self.draft_layers.inline.clone(),
        }
    }

    pub fn undo_draft(&mut self, redo: bool, now: u64) -> bool {
        if self.input.composition().is_some() {
            return false;
        }
        self.close_mention_menu();
        let current = self.draft_snapshot();
        let d = &mut self.draft_layers;
        let (from, to) = if redo {
            (&mut d.redo, &mut d.undo)
        } else {
            (&mut d.undo, &mut d.redo)
        };
        let Some(snapshot) = from.pop() else {
            return false;
        };
        push_history(to, current);
        d.inline = snapshot.inline;
        self.input.set_text(snapshot.text);
        d.inline.sync_text_selection(&mut self.input, now);
        self.sync_inline_references();
        true
    }

    pub(super) fn stage_inline_file(&mut self, attachment: ChatAttachment) {
        let before = self.draft_snapshot();
        let layers = &mut self.draft_layers;
        let at = layers.inline.range.focus;
        layers
            .inline
            .insert_reference(at, DraftReference::File(Arc::new(attachment)));
        let byte = layers.inline.plain_offset(at);
        if self.input.composition().is_none() && !self.input.selection().is_collapsed() {
            self.input.set_caret(byte, 0);
        }
        let end = self.input.text().len() + layers.inline.atoms.len();
        if let Some(last) = layers.inline.atoms.last_mut() {
            last.live &= last.offset + 1 == end;
        }
        push_history(&mut layers.undo, before);
        layers.redo.clear();
        layers.limit_file_history();
        self.sync_inline_references();
    }

    pub(super) fn remove_inline_file(&mut self, index: usize) -> bool {
        let Some(at) = self
            .draft_layer_atoms()
            .iter()
            .filter(|atom| matches!(atom.reference, Some(DraftReference::File(_))))
            .nth(index)
            .map(|atom| atom.offset)
        else {
            return false;
        };
        self.replace_draft_range(at, at + 1, "", 0)
    }

    pub(super) fn sync_inline_references(&mut self) {
        if !self.has_inline_layer_context() {
            return;
        }
        let mut files = Vec::new();
        let mut fonts = Vec::new();
        let mut skill = None;
        for item in &self.draft_layers.inline.atoms {
            match &item.reference {
                Some(DraftReference::File(file)) => files.push(file.as_ref()),
                Some(DraftReference::Font(font)) if !fonts.contains(font) => {
                    fonts.push(font.clone())
                }
                Some(DraftReference::Skill(choice)) => skill = Some(choice.clone()),
                _ => {}
            }
        }
        if !self.pending_attachments.iter().eq(files.iter().copied()) {
            self.pending_attachments = files.into_iter().cloned().collect();
        }
        self.draft_context.font_families = fonts;
        self.draft_context.skill = skill;
    }

    fn migrate_inline_references(&mut self) {
        let references = self
            .pending_attachments
            .iter()
            .cloned()
            .map(|file| DraftReference::File(Arc::new(file)))
            .chain(
                self.draft_context
                    .skill
                    .iter()
                    .cloned()
                    .map(DraftReference::Skill),
            )
            .chain(
                self.draft_context
                    .font_families
                    .iter()
                    .cloned()
                    .map(DraftReference::Font),
            );
        let inline = &mut self.draft_layers.inline;
        let selection = inline.range;
        for reference in references {
            let end = self.input.text().len() + inline.atoms.len();
            inline.insert_reference(end, reference);
        }
        if selection.focus < self.input.text().len() || !selection.is_collapsed() {
            inline.range = selection;
        }
    }

    fn observe_draft_selection(&mut self, selected: &[NodeId], now: u64) {
        let d = &mut self.draft_layers;
        // Selection is a set here. Re-anchoring the same set (or clicking the
        // same node again after deleting its atom) is not a new reference.
        if d.seen
            && d.observed_selection.len() == selected.len()
            && selected.iter().all(|id| d.observed_selection.contains(id))
        {
            return;
        }
        d.seen = true;
        d.observed_selection = selected.to_vec();
        d.inline.replace_live(self.input.text().len(), selected);
        // A canvas selection change is not a draft edit. Rebase the live
        // tail in both history stacks without rewriting their authored atoms.
        for entry in d.undo.iter_mut().chain(&mut d.redo) {
            entry.inline.replace_live(entry.text.len(), selected);
        }
        if self.input.composition().is_none() {
            d.inline.sync_text_selection(&mut self.input, now);
        }
    }

    pub(super) fn reset_layers(&mut self) {
        self.draft_layers = DraftLayers::default();
        self.note_instruction = None;
    }

    pub(super) fn set_plain_input_caret(&mut self, byte: usize, now: u64) {
        let offset = self.draft_layers.inline.before_atoms(byte);
        self.move_draft_caret_to(offset, false, now);
    }
}

impl DraftLayers {
    fn limit_file_history(&mut self) {
        let files = |inline: &InlineSelection| {
            inline
                .atoms
                .iter()
                .filter_map(|atom| match &atom.reference {
                    Some(DraftReference::File(file)) => Some(Arc::as_ptr(file)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut recent: HashSet<_> = files(&self.inline).into_iter().collect();
        let mut first = 0;
        for (index, item) in self.undo.iter().enumerate().rev() {
            recent.extend(files(&item.inline));
            if recent.len() > 8 {
                first = index + 1;
                break;
            }
        }
        self.undo.drain(..first);
    }
}

fn push_history(stack: &mut Vec<DraftSnapshot>, snapshot: DraftSnapshot) {
    if stack.len() == HISTORY_LIMIT {
        stack.remove(0);
    }
    stack.push(snapshot);
}

impl EditorState {
    pub(crate) fn clear_document_chat_layers(&mut self) {
        for chat in self.chat.tabs_mut() {
            chat.reset_layers();
            if let Some(ids) = chat.pending_layer_targets.as_mut() {
                ids.clear();
            }
        }
    }

    /// Observe a settled host selection rather than transient in-gesture sets.
    /// The floating and docked professional composers edit the same draft.
    pub fn sync_chat_draft_layers(&mut self, now: u64) {
        let ui = &self.editor_ui;
        let professional =
            ui.professional_canvas_visible() && ui.embed != EmbedHost::VsCode && !ui.host_owns_chat;
        let generation = self.document_generation();
        let chat = self.chat.active_mut();
        if chat.has_inline_layer_context() && chat.draft_layers.generation != Some(generation) {
            chat.reset_layers();
        }
        if !professional {
            return;
        }
        if !chat.has_inline_layer_context() {
            chat.draft_layers.generation = Some(generation);
            chat.draft_layers.inline.range = chat.input.selection();
            chat.migrate_inline_references();
        }
        chat.observe_draft_selection(&self.selection.set, now);
    }

    pub fn prepare_chat_composer_send(&mut self, now: u64) {
        self.sync_chat_draft_layers(now);
        self.refresh_canvas_note_instruction();
        if self.editor_ui.chat_composer_only() && self.editor_ui.sidebar_open {
            self.editor_ui.enter_chat_tab();
        }
    }

    /// Click a token's body: select the inline object, not the canvas node.
    /// An older pinned object can be removed without affecting the current
    /// canvas selection or the separate live atom at the end.
    pub fn select_chat_draft_layer(&mut self, offset: usize, now: u64) {
        if !self
            .chat
            .draft_layer_atoms()
            .iter()
            .any(|atom| atom.offset == offset)
        {
            return;
        }
        self.chat.set_draft_preedit("", 0, 0, now);
        self.chat.focused = true;
        self.chat.transcript_selection = None;
        self.codegen.code_selection = None;
        self.chat.move_draft_caret_to(offset, false, now);
        self.chat.move_draft_caret_to(offset + 1, true, now);
    }
}

pub struct PendingChatTurn {
    pub prompt: String,
    pub context: super::composer_mentions::ChatTurnContext,
    /// `None` is a legacy turn. `Some([])` explicitly targets no layers.
    pub layer_targets: Option<Vec<NodeId>>,
}

impl PendingChatTurn {
    pub fn selected_ids<'a>(&'a self, canvas: &'a SelectionState) -> &'a [NodeId] {
        self.layer_targets.as_deref().unwrap_or(&canvas.set)
    }
}

#[cfg(test)]
#[path = "draft_layers_tests.rs"]
mod tests;
