use super::*;
use crate::comment_ui::{self, CommentUiError};
use crate::comments::{CommentSnapshot, CommentStatus};
use crate::request_snapshot::narrowed_snapshot;
use crate::{CollabEditSource, CollabGateReason, EditorCommand};

const STARTER: BundledLibraryId = BundledLibraryId::Starter;

fn open_draft(state: &mut EditorState) {
    let anchor = comment_ui::comment_anchor_at(state, None, [14.0, 18.0]);
    comment_ui::begin_comment_draft(state, anchor);
}

#[test]
fn bundled_comment_gui_threads_do_not_write_document_or_enter_agent_snapshot() {
    let mut state = EditorState::new();
    assert_eq!(
        state.install_bundled_comments(STARTER, Vec::new()),
        Err(BundledCommentDataError::WrongLibrary)
    );
    let mut state = state.into_bundled_library();
    assert!(!state.document_comments_available());
    state.install_bundled_comments(STARTER, Vec::new()).unwrap();
    assert!(state.document_comments_available());
    assert!(comment_ui::can_edit_comments(&state));
    let doc = state.doc.clone();
    let rev = state.document_revision();
    let undo = state.history.past.len();

    comment_ui::toggle_comment_mode(&mut state);
    open_draft(&mut state);
    assert_eq!(
        comment_ui::comment_insert_str(&mut state, "  First  ", 1),
        Some(true)
    );
    assert_eq!(comment_ui::comment_submit(&mut state, 1), Some(Ok(true)));
    let id = state.review_comments()[0].id.clone();
    assert_eq!(state.review_comments()[0].messages[0].text, "First");
    assert_eq!(state.review_comments()[0].messages[0].author.name, "");
    assert_eq!(
        state.bundled_comment_status(),
        Some(BundledCommentStatus::PendingSave)
    );
    assert_eq!(
        state.install_bundled_comments(STARTER, Vec::new()),
        Err(BundledCommentDataError::Unavailable)
    );

    comment_ui::comment_insert_str(&mut state, "Local reply", 2);
    assert_eq!(comment_ui::comment_submit(&mut state, 2), Some(Ok(true)));
    assert_eq!(
        comment_ui::set_open_comment_status(&mut state, CommentStatus::Addressed, 3),
        Ok(true)
    );
    let thread = state.review_comment(&id).unwrap();
    assert_eq!(thread.status, CommentStatus::Addressed);
    assert_eq!(thread.messages[1].text, "Local reply");

    let command = EditorCommand::Comment(CommentCommand::Delete {
        comment_id: id.clone(),
    });
    for source in [
        CollabEditSource::User,
        CollabEditSource::Ai,
        CollabEditSource::Mcp,
    ] {
        assert_eq!(
            state.gate_document_action(command.collab_gate_action(), source),
            Err(CollabGateReason::ReadOnly)
        );
    }
    assert!(!state.apply(command));
    comment_ui::comment_insert_str(&mut state, "Unsent local reply", 4);
    let snapshot = narrowed_snapshot(&mut state);
    assert!(snapshot.is_bundled_library());
    assert!(snapshot.review_comments().is_empty());
    assert!(!snapshot.editor_ui.comments.mode);
    assert!(snapshot.editor_ui.comments.input.text().is_empty());
    assert_eq!(state.editor_ui.comments.input.text(), "Unsent local reply");
    assert!(state.review_comment(&id).is_some());
    assert!(state.comments().is_empty());
    assert!(CommentSnapshot::capture(&state).comments.is_empty());
    assert_eq!(comment_ui::delete_open_comment(&mut state), Ok(true));
    assert!(state.review_comments().is_empty());
    assert_eq!(state.doc, doc);
    assert_eq!(state.document_revision(), rev);
    assert_eq!(state.history.past.len(), undo);
}

#[test]
fn bundled_comment_limits_preserve_draft_and_read_failure_preserves_last_read() {
    let mut state = EditorState::new().into_bundled_library();
    state.install_bundled_comments(STARTER, Vec::new()).unwrap();
    open_draft(&mut state);
    // Under the regular comment character limit but over the local UTF-8 byte budget.
    let text = "\u{2603}".repeat(3000);
    comment_ui::comment_insert_str(&mut state, &text, 1);
    assert_eq!(
        comment_ui::comment_submit(&mut state, 1),
        Some(Err(CommentUiError::Bundled(BundledCommentDataError::Limit)))
    );
    assert_eq!(state.editor_ui.comments.input.text(), text);
    assert!(state.review_comments().is_empty());
    assert_eq!(
        state.bundled_comment_status(),
        Some(BundledCommentStatus::Saved)
    );

    open_draft(&mut state);
    comment_ui::comment_insert_str(&mut state, "Keep this readable", 2);
    assert_eq!(comment_ui::comment_submit(&mut state, 2), Some(Ok(true)));
    state.acknowledge_bundled_comment_save(STARTER, true);
    state.bundled_comment_load_failed(STARTER);
    assert!(state.document_comments_available());
    assert!(!comment_ui::can_edit_comments(&state));
    assert_eq!(
        state.bundled_comment_status(),
        Some(BundledCommentStatus::LoadFailed)
    );
    assert_eq!(
        state.review_comments()[0].messages[0].text,
        "Keep this readable"
    );
    assert_eq!(
        comment_ui::delete_open_comment(&mut state),
        Err(CommentUiError::Bundled(
            BundledCommentDataError::Unavailable
        ))
    );
    assert_eq!(state.review_comments().len(), 1);
}
