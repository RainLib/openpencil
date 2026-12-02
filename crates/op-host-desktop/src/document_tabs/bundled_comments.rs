//! Bind and flush per-tab library comments through the desktop's profile.

use op_editor_core::{
    comment_ui::{close_comment_popover, CommentPopover},
    BundledCommentStatus, EditorState, Locale,
};

use super::bundled_comment_file::FileBinding;
use super::DocumentTabId;
use crate::{message_dialog, DesktopApp};

/// A bad file opens the library with an honest, non-writing provider. It
/// remains intact, and Refresh tries a fresh bounded read of the same file.
pub(super) fn load(state: &mut EditorState, binding: &mut FileBinding) {
    state.editor_ui.comments.clear_hit_cache();
    if let Err(error) = binding.load(state) {
        eprintln!("[library comments] load: {error}");
        state.bundled_comment_load_failed(binding.library());
        return;
    }
    if let Some(CommentPopover::Thread { id }) = state.editor_ui.comments.open.as_ref() {
        if state.review_comment(id).is_none() {
            close_comment_popover(state);
        }
    }
}

fn save(state: &mut EditorState, binding: &mut FileBinding) {
    let result = binding.save(state);
    if let Err(error) = &result {
        eprintln!("[library comments] save: {error}");
    }
    state.acknowledge_bundled_comment_save(binding.library(), result.is_ok());
}

fn dirty(state: &EditorState) -> bool {
    state
        .bundled_comment_status()
        .is_some_and(BundledCommentStatus::has_unsaved_edits)
}

impl DesktopApp {
    /// Drive new edits once, or an explicit Refresh/Retry. A write failure
    /// leaves the live buffer intact without retrying on every frame.
    pub(crate) fn pump_bundled_comments(&mut self) -> bool {
        let Some(binding) = self
            .document_tabs
            .active
            .and_then(|id| self.document_tabs.slot(id))
            .and_then(|slot| slot.bundled_comments.as_mut())
        else {
            return false;
        };
        let state = self.host.editor_state_mut();
        if state.bundled_library_id() != Some(binding.library()) {
            return false;
        }
        let refresh = state.take_bundled_comment_refresh();
        match state.bundled_comment_status() {
            Some(BundledCommentStatus::PendingSave) => save(state, binding),
            Some(BundledCommentStatus::SaveFailed) if refresh => save(state, binding),
            Some(BundledCommentStatus::Saved | BundledCommentStatus::LoadFailed) if refresh => {
                load(state, binding)
            }
            _ => return false,
        }
        if state.bundled_comment_status() == Some(BundledCommentStatus::SaveFailed) {
            state.editor_ui.show_toast(
                "bundledComments.saveFailed",
                Vec::new(),
                op_editor_core::editor_toast::EditorToastLevel::Warn,
                self.clock_start.elapsed().as_millis() as u64,
            );
        }
        self.host.mark_editor_state_dirty();
        self.redraw_dirty = true;
        self.sync_document_tab_view();
        true
    }

    pub(crate) fn confirm_active_bundled_comments_close(&mut self) -> bool {
        self.document_tabs
            .active
            .is_none_or(|id| self.confirm_bundled_comments_close(id))
    }

    pub(super) fn confirm_bundled_comments_close(&mut self, id: DocumentTabId) -> bool {
        self.confirm_bundled_comments_close_with(id, |locale| {
            let t = |key| op_i18n::translate(locale, key);
            matches!(
                message_dialog::ask_yes_no(
                    t("bundledComments.discardTitle"),
                    t("bundledComments.discardBody"),
                    rfd::MessageLevel::Warning,
                ),
                Some(message_dialog::Choice::Yes)
            )
        })
    }

    pub(super) fn confirm_bundled_comments_close_with(
        &mut self,
        id: DocumentTabId,
        discard: impl FnOnce(Locale) -> bool,
    ) -> bool {
        let Some(slot) = self.document_tabs.slot(id) else {
            return true;
        };
        let state = match &mut slot.parked {
            Some(tab) => tab.state.as_mut(),
            None => self.host.editor_state_mut(),
        };
        if !dirty(state) {
            return true;
        }
        if let Some(binding) = &mut slot.bundled_comments {
            save(state, binding);
        }
        let still_dirty = dirty(state);
        let locale = state.editor_ui.locale;
        self.host.mark_editor_state_dirty();
        self.redraw_dirty = true;
        self.sync_document_tab_view();
        // Do not clear dirty state merely for accepting the dialog. A
        // subsequent tab's cancelled close may leave this tab live.
        !still_dirty || discard(locale)
    }

    /// Some shutdown paths bypass confirmation. Try pending new writes,
    /// but don't retry known failures or reinstate deliberately discarded work.
    pub(crate) fn flush_pending_bundled_comments_on_exit(&mut self) {
        for slot in &mut self.document_tabs.slots {
            let Some(binding) = &mut slot.bundled_comments else {
                continue;
            };
            let state = match &mut slot.parked {
                Some(tab) => tab.state.as_mut(),
                None => self.host.editor_state_mut(),
            };
            if state.bundled_comment_status() == Some(BundledCommentStatus::PendingSave) {
                save(state, binding);
            }
        }
    }
}
