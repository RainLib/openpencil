//! Desktop bundle feedback in transient editor state. The desktop host owns
//! the file binding. These threads never enter PenDocument or its history.

use std::collections::HashSet;
use std::fmt;

use crate::comments::{
    apply_to_comment_list, check_anchor, check_text, CanvasComment, CommentAuthor,
    CommentAuthorKind, CommentCommand, CommentError, CommentLookup,
};
use crate::document_authority::DocumentProvenance;
use crate::{BundledLibraryId, EditorState};

pub const MAX_BUNDLED_COMMENT_FILE_BYTES: usize = 256 * 1024;
const MAX_THREAD_BYTES: usize = MAX_BUNDLED_COMMENT_FILE_BYTES - 256; // disk envelope
const MAX_THREADS: usize = 128;
const MAX_REPLIES_WITH_FIRST: usize = 32;
const MAX_MESSAGE_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundledCommentStatus {
    Saved,
    PendingSave,
    SaveFailed,
    LoadFailed,
}

impl BundledCommentStatus {
    pub fn has_unsaved_edits(self) -> bool {
        matches!(self, Self::PendingSave | Self::SaveFailed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundledCommentDataError {
    Unavailable,
    WrongLibrary,
    InvalidThread,
    InvalidEdit(CommentError),
    Limit,
}

impl fmt::Display for BundledCommentDataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "the local comments provider is unavailable",
            Self::WrongLibrary => "the comments do not belong to the mounted library",
            Self::InvalidThread => "invalid local comment thread data",
            Self::InvalidEdit(_) => "invalid local comment edit",
            Self::Limit => "local comments exceed their storage limits",
        })
    }
}

impl std::error::Error for BundledCommentDataError {}

#[derive(Debug, Clone)]
pub(crate) struct BundledComments {
    threads: Vec<CanvasComment>,
    status: BundledCommentStatus,
    refresh_requested: bool,
}

impl EditorState {
    pub(crate) fn bundled_comments_slot(&mut self) -> Option<&mut Option<BundledComments>> {
        match &mut self.document_provenance {
            DocumentProvenance::BundledLibrary { comments, .. } => Some(comments),
            DocumentProvenance::Editable => None,
        }
    }

    fn bundled_comments(&self) -> Option<&BundledComments> {
        match &self.document_provenance {
            DocumentProvenance::BundledLibrary { comments, .. } => comments.as_ref(),
            DocumentProvenance::Editable => None,
        }
    }

    /// Threads displayed by the editor. Canonical/MCP callers must keep
    /// using `comments()`; the library provider is local to the GUI.
    pub fn review_comments(&self) -> &[CanvasComment] {
        if self.is_bundled_library() {
            self.bundled_comments()
                .map_or(&[], |sidecar| sidecar.threads.as_slice())
        } else {
            self.comments()
        }
    }

    pub fn review_comment(&self, id: &str) -> Option<&CanvasComment> {
        self.review_comments().iter().find(|thread| thread.id == id)
    }

    pub fn bundled_comment_status(&self) -> Option<BundledCommentStatus> {
        self.bundled_comments().map(|sidecar| sidecar.status)
    }

    /// Host attachment after a bounded read from the profile. A reload
    /// cannot discard a pending edit, and a regular file is not a bundle.
    pub fn install_bundled_comments(
        &mut self,
        id: BundledLibraryId,
        threads: Vec<CanvasComment>,
    ) -> Result<(), BundledCommentDataError> {
        if self.bundled_library_id() != Some(id) {
            return Err(BundledCommentDataError::WrongLibrary);
        }
        if self
            .bundled_comment_status()
            .is_some_and(BundledCommentStatus::has_unsaved_edits)
        {
            return Err(BundledCommentDataError::Unavailable);
        }
        validate_threads(self, &threads)?;
        *self
            .bundled_comments_slot()
            .expect("validated bundle identity") = Some(BundledComments {
            threads,
            status: BundledCommentStatus::Saved,
            refresh_requested: false,
        });
        Ok(())
    }

    /// Keep any last-known-good threads readable if refreshing fails.
    /// Unknown storage must never become an empty, writable baseline.
    pub fn bundled_comment_load_failed(&mut self, id: BundledLibraryId) {
        if self.bundled_library_id() != Some(id) {
            return;
        }
        let slot = self
            .bundled_comments_slot()
            .expect("validated bundle identity");
        let provider = slot.get_or_insert_with(|| BundledComments {
            threads: Vec::new(),
            status: BundledCommentStatus::LoadFailed,
            refresh_requested: false,
        });
        if !provider.status.has_unsaved_edits() {
            provider.status = BundledCommentStatus::LoadFailed;
            provider.refresh_requested = false;
        }
    }

    pub fn acknowledge_bundled_comment_save(&mut self, id: BundledLibraryId, saved: bool) {
        if self.bundled_library_id() != Some(id) {
            return;
        }
        if let Some(provider) = self.bundled_comments_slot().and_then(Option::as_mut) {
            if provider.status.has_unsaved_edits() {
                provider.status = if saved {
                    BundledCommentStatus::Saved
                } else {
                    BundledCommentStatus::SaveFailed
                };
            }
        }
    }

    pub fn request_bundled_comment_refresh(&mut self) {
        if let Some(provider) = self.bundled_comments_slot().and_then(Option::as_mut) {
            provider.refresh_requested = true;
        }
    }

    pub fn take_bundled_comment_refresh(&mut self) -> bool {
        self.bundled_comments_slot()
            .and_then(Option::as_mut)
            .is_some_and(|provider| std::mem::take(&mut provider.refresh_requested))
    }

    pub(crate) fn can_write_bundled_comments(&self) -> bool {
        self.bundled_comment_status()
            .is_some_and(|status| status != BundledCommentStatus::LoadFailed)
    }

    pub(crate) fn apply_bundled_comment(
        &mut self,
        mut cmd: CommentCommand,
    ) -> Result<(), BundledCommentDataError> {
        if !self.can_write_bundled_comments() {
            return Err(BundledCommentDataError::Unavailable);
        }
        // A local UI comment never persists account or agent identity.
        if let CommentCommand::Add { author, text, .. }
        | CommentCommand::Reply { author, text, .. } = &mut cmd
        {
            if text.trim().len() > MAX_MESSAGE_BYTES {
                return Err(BundledCommentDataError::Limit);
            }
            *author = local_author();
        }
        ReviewCommentLookup(self)
            .check_comment_command(&cmd)
            .map_err(BundledCommentDataError::InvalidEdit)?;
        let mut candidate = self.review_comments().to_vec();
        apply_to_comment_list(&mut candidate, cmd);
        validate_threads(self, &candidate)?;
        let provider = self
            .bundled_comments_slot()
            .and_then(Option::as_mut)
            .expect("checked provider");
        provider.threads = candidate;
        provider.status = BundledCommentStatus::PendingSave;
        Ok(())
    }
}

pub(crate) fn local_author() -> CommentAuthor {
    CommentAuthor {
        name: String::new(),
        kind: CommentAuthorKind::User,
    }
}

/// The GUI validates ids and anchors against the selected provider without
/// changing the document-only lookup that agent and MCP paths already use.
pub(crate) struct ReviewCommentLookup<'a>(pub &'a EditorState);

impl CommentLookup for ReviewCommentLookup<'_> {
    fn comment_list(&self) -> &[CanvasComment] {
        self.0.review_comments()
    }

    fn comment_page_by_id(&self, page_id: &str) -> Option<usize> {
        self.0.comment_page_by_id(page_id)
    }

    fn comment_page_of_node(&self, node_id: &str) -> Option<usize> {
        self.0.comment_page_of_node(node_id)
    }
}

fn validate_threads(
    state: &EditorState,
    threads: &[CanvasComment],
) -> Result<(), BundledCommentDataError> {
    use BundledCommentDataError::{InvalidThread, Limit};
    if threads.len() > MAX_THREADS {
        return Err(Limit);
    }
    let mut ids = HashSet::new();
    for thread in threads {
        if thread.id.len() > 64
            || !thread.id.starts_with("cm_")
            || !thread
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || !ids.insert(thread.id.as_str())
            || thread.messages.is_empty()
            || check_anchor(state, &thread.anchor).is_err()
        {
            return Err(InvalidThread);
        }
        if thread.messages.len() > MAX_REPLIES_WITH_FIRST {
            return Err(Limit);
        }
        for message in &thread.messages {
            if message.text.len() > MAX_MESSAGE_BYTES {
                return Err(Limit);
            }
            if message.author.kind != CommentAuthorKind::User
                || !message.author.name.is_empty()
                || check_text(&message.text).is_err()
            {
                return Err(InvalidThread);
            }
        }
    }
    if serde_json::to_vec(threads)
        .map_err(|_| InvalidThread)?
        .len()
        > MAX_THREAD_BYTES
    {
        return Err(Limit);
    }
    Ok(())
}

#[cfg(test)]
#[path = "bundled_comments_tests.rs"]
mod tests;
