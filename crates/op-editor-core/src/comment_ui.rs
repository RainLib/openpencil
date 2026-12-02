//! GUI state and transitions for canvas comments.
//!
//! Both hosts drive the same flow: the toolbar toggles comment mode, a
//! canvas press in comment mode opens a draft pinned to the node (or
//! point) under the cursor, typing fills the popover input, Enter posts,
//! and the popover's buttons change status or delete the thread. Document
//! feedback uses the normal command and undo path. A mounted bundle routes
//! the same GUI actions to its separate local provider.
//!
//! Wasm32-clean: geometry is plain `[x, y, w, h]` arrays so the widget
//! layer can cache its hit regions here without a widget dependency.

use crate::bundled_comments::{local_author, ReviewCommentLookup};
use crate::comments::{
    CommentAnchor, CommentAuthor, CommentAuthorKind, CommentCommand, CommentLookup, CommentStatus,
};
use crate::{
    BundledCommentDataError, CollabEditSource, CollabGateReason, EditorCommand, EditorState,
};
use jian_core::text_input::TextInputState;

/// What the comment popover is showing.
#[derive(Debug, Clone, PartialEq)]
pub enum CommentPopover {
    /// A new thread being composed at `anchor`; nothing is in the
    /// document until it is posted.
    Draft { anchor: CommentAnchor },
    /// An existing thread.
    Thread { id: String },
}

/// A clickable region of the popover.
#[derive(Debug, Clone, PartialEq)]
pub enum CommentPopoverHit {
    Close,
    Delete,
    Input,
    Submit,
    SetStatus(CommentStatus),
    /// Inside the card but on no control — swallowed.
    Body,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CommentListFilter {
    #[default]
    Open,
    Resolved,
}

/// Comment UI state on `EditorUiState`. Transient: never serialized.
#[derive(Debug, Clone, Default)]
pub struct CommentUiState {
    /// Comment mode is armed (toolbar toggle): canvas presses place pins.
    pub mode: bool,
    pub list_filter: CommentListFilter,
    pub list_scroll: f32,
    pub markers_hidden: bool,
    pub list_menu_open: bool,
    /// The open popover, if any.
    pub open: Option<CommentPopover>,
    /// The popover's text input (new comment or reply).
    pub input: TextInputState,
    /// Popover hover target — drives the button wash.
    pub hover: Option<CommentPopoverHit>,
    /// Card rect from the last paint (`[x, y, w, h]`). Popover height
    /// depends on wrapped message text, which only paint can measure, so
    /// the press path reads the regions paint cached here.
    pub popover_rect: Option<[f32; 4]>,
    /// Control regions from the last paint, top-most last.
    pub popover_hits: Vec<(CommentPopoverHit, [f32; 4])>,
}

impl CommentUiState {
    /// Whether the popover input owns the keyboard.
    pub fn owns_keyboard(&self) -> bool {
        self.open.is_some()
    }

    /// Resolve a press against the regions cached by the last paint.
    pub fn popover_hit(&self, x: f32, y: f32) -> Option<CommentPopoverHit> {
        let inside = |r: &[f32; 4]| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3];
        let card = self.popover_rect.filter(|_| self.open.is_some())?;
        if !inside(&card) {
            return None;
        }
        Some(
            self.popover_hits
                .iter()
                .rev()
                .find(|(_, r)| inside(r))
                .map(|(hit, _)| hit.clone())
                .unwrap_or(CommentPopoverHit::Body),
        )
    }

    fn close(&mut self) {
        self.open = None;
        self.input = TextInputState::default();
        self.clear_hit_cache();
    }

    pub fn clear_hit_cache(&mut self) {
        self.hover = None;
        self.popover_rect = None;
        self.popover_hits.clear();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentUiError {
    Document(CollabGateReason),
    Bundled(BundledCommentDataError),
}

impl EditorState {
    pub fn comment_input_owns_keyboard(&self) -> bool {
        self.editor_ui.comments.owns_keyboard()
            && (!self.is_bundled_library()
                || (self.can_write_bundled_comments() && !self.chat.focused))
    }
}

/// Transfer focus from the bundled editor's separate Chat composer without
/// destroying either input's draft.
pub fn focus_comment_input(state: &mut EditorState) {
    if state.is_bundled_library() {
        state.chat.focused = false;
    }
}

/// Toggle comment mode. Leaving it drops an unposted draft.
pub fn toggle_comment_mode(state: &mut EditorState) {
    if !state.document_comments_available() {
        return;
    }
    let before = state.inspector_presentation();
    let ui = &mut state.editor_ui.comments;
    ui.mode = !ui.mode;
    ui.list_menu_open = false;
    if !ui.mode && matches!(ui.open, Some(CommentPopover::Draft { .. })) {
        ui.close();
    }
    state.reconcile_inspector_presentation(before);
}

/// Open a draft at `anchor`, replacing whatever the popover showed.
pub fn begin_comment_draft(state: &mut EditorState, anchor: CommentAnchor) {
    focus_comment_input(state);
    let ui = &mut state.editor_ui.comments;
    ui.close();
    ui.open = Some(CommentPopover::Draft { anchor });
}

/// Open an existing thread.
pub fn open_comment_thread(state: &mut EditorState, id: &str) {
    focus_comment_input(state);
    let ui = &mut state.editor_ui.comments;
    if matches!(&ui.open, Some(CommentPopover::Thread { id: open }) if open == id) {
        return;
    }
    ui.close();
    ui.open = Some(CommentPopover::Thread { id: id.to_owned() });
}

/// Close the popover. `true` when something was open.
pub fn close_comment_popover(state: &mut EditorState) -> bool {
    let was_open = state.editor_ui.comments.open.is_some();
    state.editor_ui.comments.close();
    was_open
}

/// Escape: close the popover first, then leave comment mode.
pub fn comment_escape(state: &mut EditorState) -> bool {
    if std::mem::take(&mut state.editor_ui.comments.list_menu_open) {
        return true;
    }
    if close_comment_popover(state) {
        return true;
    }
    if state.editor_ui.comments.mode {
        toggle_comment_mode(state);
        return true;
    }
    false
}

/// Typed character into the popover input. `None` when it is closed.
pub fn comment_text(state: &mut EditorState, c: char, now_ms: u64) -> Option<bool> {
    if !state.comment_input_owns_keyboard() {
        return None;
    }
    let ui = &mut state.editor_ui.comments;
    if c.is_control() {
        return Some(false);
    }
    let mut buf = [0u8; 4];
    ui.input.insert_str(c.encode_utf8(&mut buf), now_ms);
    Some(true)
}

/// Pasted / IME-committed text into the popover input.
pub fn comment_insert_str(state: &mut EditorState, text: &str, now_ms: u64) -> Option<bool> {
    if !state.comment_input_owns_keyboard() {
        return None;
    }
    let ui = &mut state.editor_ui.comments;
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    if clean.is_empty() {
        return Some(false);
    }
    ui.input.insert_str(&clean, now_ms);
    Some(true)
}

/// Backspace in the popover input. `None` when it is closed.
pub fn comment_backspace(state: &mut EditorState, now_ms: u64) -> Option<bool> {
    if !state.comment_input_owns_keyboard() {
        return None;
    }
    let ui = &mut state.editor_ui.comments;
    let before = ui.input.text().len();
    ui.input.backspace(now_ms);
    Some(ui.input.text().len() != before)
}

/// Forward-Delete in the popover input. `None` when it is closed.
pub fn comment_delete_forward(state: &mut EditorState, now_ms: u64) -> Option<bool> {
    if !state.comment_input_owns_keyboard() {
        return None;
    }
    let ui = &mut state.editor_ui.comments;
    let before = ui.input.text().len();
    ui.input.delete_forward(now_ms);
    Some(ui.input.text().len() != before)
}

/// Enter / the Post button: post the draft or the reply.
///
/// `None` when the popover is closed; `Some(Ok(changed))` otherwise, or
/// a refusal from the active provider.
pub fn comment_submit(
    state: &mut EditorState,
    now_ms: u64,
) -> Option<Result<bool, CommentUiError>> {
    let open = state.editor_ui.comments.open.clone()?;
    let text = state.editor_ui.comments.input.text().trim().to_owned();
    if text.is_empty() {
        return Some(Ok(false));
    }
    let author = user_author(state);
    let (cmd, opened) = match open {
        CommentPopover::Draft { anchor } => {
            let id = ReviewCommentLookup(state).next_comment_id(now_ms);
            (
                CommentCommand::Add {
                    id: id.clone(),
                    anchor,
                    author,
                    text,
                    at_ms: now_ms,
                },
                Some(id),
            )
        }
        CommentPopover::Thread { id } => (
            CommentCommand::Reply {
                comment_id: id,
                author,
                text,
                at_ms: now_ms,
            },
            None,
        ),
    };
    let result = apply_comment_ui_command(state, cmd);
    if matches!(result, Ok(true)) {
        state.editor_ui.comments.input = TextInputState::default();
        if let Some(id) = opened {
            state.editor_ui.comments.open = Some(CommentPopover::Thread { id });
        }
    }
    Some(result)
}

/// Enter from a host keyboard path: post and surface provider refusals.
/// `None` when the popover is closed.
pub fn comment_enter(state: &mut EditorState, now_ms: u64) -> Option<bool> {
    if !state.comment_input_owns_keyboard() {
        // A read-only local thread has no input. Enter on the card is a
        // no-op, not permission to submit an unfocused left Chat draft.
        return (state.is_bundled_library()
            && state.editor_ui.comments.open.is_some()
            && !state.chat.focused)
            .then_some(true);
    }
    let result = comment_submit(state, now_ms)?;
    Some(settle(state, result, now_ms))
}

/// Resolve a GUI comment edit: `Ok(changed)` passes through; a refusal
/// becomes a notice or toast (and a repaint).
pub fn settle(state: &mut EditorState, result: Result<bool, CommentUiError>, now_ms: u64) -> bool {
    match result {
        Ok(changed) => changed,
        Err(CommentUiError::Document(reason)) => {
            state.notify_document_rejection(reason, now_ms);
            true
        }
        Err(CommentUiError::Bundled(reason)) => {
            let key = match reason {
                BundledCommentDataError::Limit => "bundledComments.limit",
                BundledCommentDataError::Unavailable => "bundledComments.unavailable",
                _ => "bundledComments.invalid",
            };
            state.editor_ui.show_toast(
                key,
                Vec::new(),
                crate::editor_toast::EditorToastLevel::Warn,
                now_ms,
            );
            true
        }
    }
}

/// Change the open thread's status from a popover button.
pub fn set_open_comment_status(
    state: &mut EditorState,
    status: CommentStatus,
    now_ms: u64,
) -> Result<bool, CommentUiError> {
    let Some(CommentPopover::Thread { id }) = state.editor_ui.comments.open.clone() else {
        return Ok(false);
    };
    let result = apply_comment_ui_command(
        state,
        CommentCommand::SetStatus {
            comment_id: id,
            status,
            at_ms: now_ms,
        },
    );
    // An archived thread's pin disappears, so its popover goes too.
    if matches!(result, Ok(true)) && status == CommentStatus::Archived {
        state.editor_ui.comments.close();
    }
    result
}

/// Delete the open thread (or discard the draft).
pub fn delete_open_comment(state: &mut EditorState) -> Result<bool, CommentUiError> {
    match state.editor_ui.comments.open.clone() {
        Some(CommentPopover::Thread { id }) => {
            let result = apply_comment_ui_command(state, CommentCommand::Delete { comment_id: id });
            if matches!(result, Ok(true)) {
                state.editor_ui.comments.close();
            }
            result
        }
        Some(CommentPopover::Draft { .. }) => Ok(close_comment_popover(state)),
        None => Ok(false),
    }
}

/// Route a GUI command to its authorized provider. Only document comments
/// take an undo step. Document validation returns `Ok(false)` on refusal.
pub fn apply_comment_ui_command(
    state: &mut EditorState,
    cmd: CommentCommand,
) -> Result<bool, CommentUiError> {
    if state.is_bundled_library() {
        state
            .apply_bundled_comment(cmd)
            .map_err(CommentUiError::Bundled)?;
        return Ok(true);
    }
    let command = EditorCommand::Comment(cmd);
    state
        .gate_document_action(command.collab_gate_action(), CollabEditSource::User)
        .map_err(CommentUiError::Document)?;
    let EditorCommand::Comment(cmd) = &command else {
        return Ok(false);
    };
    if state.check_comment_command(cmd).is_err() {
        return Ok(false);
    }
    state.commit_history();
    Ok(state.apply(command))
}

/// The editable document's feedback is not the hosted snapshot's threads.
/// Paint and draft placement follow the same write rule as the command.
pub fn can_edit_comments(state: &EditorState) -> bool {
    use crate::{CollabDocumentMutation, CollabGateAction, CollabUnsupportedFeature};
    if state.is_bundled_library() {
        return state.can_write_bundled_comments();
    }
    state
        .gate_document_action(
            CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                CollabUnsupportedFeature::RootMetadata,
            )),
            CollabEditSource::User,
        )
        .is_ok()
}

/// The signed-in display name, or an empty name the UI shows as "You".
fn user_author(state: &EditorState) -> CommentAuthor {
    if state.is_bundled_library() {
        return local_author();
    }
    let name = match &state.editor_ui.account {
        crate::account_state::AccountState::SignedIn { display_name, .. } => display_name.clone(),
        crate::account_state::AccountState::Anonymous => String::new(),
    };
    CommentAuthor {
        kind: CommentAuthorKind::User,
        name,
    }
}

/// Anchor for a press at `doc_point` on the active page: pinned to
/// `node` (with the offset from its top-left) when one is under the
/// cursor, else to the point itself.
pub fn comment_anchor_at(
    state: &EditorState,
    node: Option<(&str, [f32; 2])>,
    doc_point: [f32; 2],
) -> CommentAnchor {
    let page_id = state
        .doc
        .pages
        .as_ref()
        .and_then(|pages| pages.get(state.ui.active_page_index))
        .map(|page| page.id.clone());
    match node {
        Some((id, origin)) => CommentAnchor {
            page_id,
            node_id: Some(id.to_owned()),
            x: Some(f64::from(doc_point[0] - origin[0])),
            y: Some(f64::from(doc_point[1] - origin[1])),
        },
        None => CommentAnchor {
            page_id,
            node_id: None,
            x: Some(f64::from(doc_point[0])),
            y: Some(f64::from(doc_point[1])),
        },
    }
}

#[cfg(test)]
#[path = "comment_ui_tests.rs"]
mod tests;
