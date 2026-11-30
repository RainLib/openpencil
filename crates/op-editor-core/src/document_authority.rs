//! Trusted provenance of the mounted editor document, never file metadata.

use crate::bundled_comments::BundledComments;
use crate::{
    CollabEditSource, CollabGateAction, CollabGateReason, EditorCommand, EditorState, Tool,
};

/// Compiled catalogue identity. A file name, document field or imported kit
/// cannot select this identity or its app-profile review store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundledLibraryId {
    Starter,
}

#[derive(Clone, Debug, Default)]
pub(crate) enum DocumentProvenance {
    #[default]
    Editable,
    BundledLibrary {
        id: BundledLibraryId,
        comments: Option<BundledComments>,
    },
}

impl EditorState {
    /// A host may designate the fresh state of a compiled-in library before
    /// mounting it. Ordinary Open and metadata ingestion never call this.
    pub fn into_bundled_library(mut self) -> Self {
        self.document_provenance = DocumentProvenance::BundledLibrary {
            id: BundledLibraryId::Starter,
            comments: None,
        };
        self.editor_ui.comments = Default::default();
        self.reconcile_read_only_canvas_tool();
        self
    }

    pub fn is_bundled_library(&self) -> bool {
        self.bundled_library_id().is_some()
    }

    pub fn bundled_library_id(&self) -> Option<BundledLibraryId> {
        match &self.document_provenance {
            DocumentProvenance::Editable => None,
            DocumentProvenance::BundledLibrary { id, .. } => Some(*id),
        }
    }

    pub fn read_only_canvas(&self) -> bool {
        self.is_bundled_library() || self.editor_ui.collab.read_only_canvas()
    }

    pub fn allows_canvas_tool(&self, tool: Tool) -> bool {
        if tool == Tool::Browser {
            return crate::browser_layer::authoring_available(self);
        }
        matches!(tool, Tool::Select | Tool::Hand) || !self.read_only_canvas()
    }

    /// Authoring has document threads; a bundle needs a mounted local
    /// provider. A provider with a read error can still show its status.
    pub fn document_comments_available(&self) -> bool {
        !self.is_bundled_library() || self.bundled_comment_status().is_some()
    }

    pub(crate) fn check_document_provenance(
        &self,
        action: CollabGateAction,
    ) -> Result<(), CollabGateReason> {
        if self.is_bundled_library()
            && !matches!(
                action,
                CollabGateAction::LocalUi | CollabGateAction::SaveFork
            )
        {
            return Err(CollabGateReason::ReadOnly);
        }
        Ok(())
    }

    pub(crate) fn allows_bundled_command(&self, command: &EditorCommand) -> bool {
        !self.is_bundled_library() || command.collab_gate_action() == CollabGateAction::LocalUi
    }

    /// Compose local document authority with the independent collaboration
    /// policy. This covers in-place replacement, not switching desktop tabs.
    pub fn gate_document_action(
        &self,
        action: CollabGateAction,
        source: CollabEditSource,
    ) -> Result<(), CollabGateReason> {
        self.check_document_provenance(action)?;
        self.editor_ui.collab.gate(action, source)
    }

    pub fn notify_document_rejection(&mut self, reason: CollabGateReason, now_ms: u64) {
        if self.is_bundled_library() && reason == CollabGateReason::ReadOnly {
            self.editor_ui.show_toast(
                "bundledLibrary.readOnly",
                Vec::new(),
                crate::editor_toast::EditorToastLevel::Info,
                now_ms,
            );
        } else {
            self.editor_ui
                .collab
                .set_notice(reason.notice_kind(), now_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CollabDocumentMutation, CollabGatePolicy};

    #[test]
    fn bundle_authority_is_not_a_collab_role_or_a_document_value() {
        let mut state = EditorState::starter();
        state.editor_ui.comments.mode = true;
        assert!(!state.read_only_canvas());
        let mut library = state.into_bundled_library();
        let before = library.doc.clone();
        assert!(library.read_only_canvas());
        assert!(!library.editor_ui.comments.mode);
        assert!(library.editor_ui.collab.authenticated_session().is_none());
        for source in [
            CollabEditSource::User,
            CollabEditSource::Ai,
            CollabEditSource::Mcp,
        ] {
            for action in [
                CollabGateAction::Document(CollabDocumentMutation::BasicNodeInsert),
                CollabGateAction::ReplaceDocument,
                CollabGateAction::SaveShared,
                CollabGateAction::GlobalUndo,
                CollabGateAction::GlobalRedo,
            ] {
                assert_eq!(
                    library.gate_document_action(action, source),
                    Err(CollabGateReason::ReadOnly)
                );
            }
        }
        assert_eq!(
            library.gate_document_action(CollabGateAction::SaveFork, CollabEditSource::User),
            Ok(())
        );
        assert_eq!(
            library.apply_collab_gated(
                EditorCommand::DeleteSelected,
                CollabGatePolicy::default(),
                CollabEditSource::Ai
            ),
            Err(CollabGateReason::ReadOnly)
        );
        library.replace_document_with_undo(EditorState::new().doc);
        assert_eq!(library.doc, before);
        assert!(!EditorState::from_document(before).is_bundled_library());
    }
}
