use super::comments::{Binding, Completion, Operation};
use super::*;
use crate::file_actions::{save_file_name, serialize_save_payload, SavePayloadTarget};
use jian_ops_schema::node::PenNode;
use op_editor_core::{comment_ui, walkers, BundledCommentStatus, NodeId};

pub(crate) const SOURCE: &str = include_str!("../../../op-host-desktop/assets/starter-library.op");

#[test]
fn bundled_library_query_is_explicit_top_level_and_fail_closed() {
    assert_eq!(
        resolve_mode(true, "?locale=zh-CN"),
        Ok(Mode::Standard {
            offer_library: true
        })
    );
    for query in [
        "?embed=vscode",
        "?%65mbed=unknown",
        "?tenant=owner",
        "?viewer=1",
    ] {
        assert_eq!(
            resolve_mode(true, query),
            Ok(Mode::Standard {
                offer_library: false
            })
        );
    }
    assert_eq!(
        resolve_mode(false, ""),
        Ok(Mode::Standard {
            offer_library: false
        })
    );
    assert_eq!(
        resolve_mode(true, "?openpencil-library=starter&locale=ja"),
        Ok(Mode::Library { locale: Locale::Ja })
    );
    for query in [
        "?openpencil-library",
        "?openpencil-library=other",
        "?openpencil-library=starter&tenant=owner",
        "?openpencil-library=starter&embed=vscode",
        "?openpencil-library=starter&url=other.op",
        "?openpencil-library=starter&openpencil-library=starter",
    ] {
        assert!(resolve_mode(true, query).is_err(), "{query}");
    }
    assert!(resolve_mode(false, "?openpencil-library=starter").is_err());
}

#[test]
fn bundled_library_archive_mounts_real_components_and_uses_shared_camera() {
    for malformed in [
        "",
        "<!doctype html>",
        "{invalid",
        r#"{"version":"1.0.0","children":[]}"#,
    ] {
        assert!(load_source(malformed, Locale::EnUs).is_err());
    }
    let state = load_source(SOURCE, Locale::EnUs).unwrap();
    assert_eq!(state.active_page_background_color(), Some("#F5F5F5"));
    assert!(state.is_bundled_library());
    assert!(state.read_only_canvas());
    assert!(state.chat.available_models.is_empty());
    assert_eq!(
        state.editor_ui.browser_library_menu,
        BrowserLibraryMenu::DownloadCopy
    );
    let view =
        op_editor_ui::widgets::bundled_catalog::opening_viewport(&state, 1280.0, 1130.0).unwrap();
    assert_eq!(view.zoom, 0.4);
    assert_eq!(state.components.document_origins(&state.doc).count(), 27);
    assert!(state
        .components
        .is_document_backed(&NodeId::new("cat-record-row")));
    assert!(
        matches!(walkers::find_node(state.active_children(), &NodeId::new("cat-record-map")),
        Some(PenNode::Ref(reference)) if reference.target == "cat-record-row" && reference.children.is_none())
    );
    assert!(
        matches!(walkers::find_node(state.active_children(), &NodeId::new("cat-action-demo")),
        Some(PenNode::Ref(reference)) if reference.target == "cat-action-primary" && reference.children.is_none())
    );
    for action in [
        FileAction::New,
        FileAction::Open,
        FileAction::Save,
        FileAction::OpenBundledLibrary,
        FileAction::ExportImageConfirm,
    ] {
        assert!(!allows_file_action(action));
    }
    assert!(allows_file_action(FileAction::SaveAs));
}

fn post(state: &mut EditorState, text: &str, now: u64) {
    let anchor = comment_ui::comment_anchor_at(
        state,
        Some(("starter-row-harbor", [34.0, 53.0])),
        [40.0, 60.0],
    );
    comment_ui::begin_comment_draft(state, anchor);
    comment_ui::comment_insert_str(state, text, now);
    assert_eq!(comment_ui::comment_submit(state, now), Some(Ok(true)));
}

#[test]
fn bundled_library_comments_round_trip_locally_but_save_as_is_editable_and_clean() {
    let mut state = load_source(SOURCE, Locale::EnUs).unwrap();
    let mut binding = Binding::default();
    assert!(matches!(binding.next(&mut state), Some(Operation::Load)));
    binding.finish(&mut state, Completion::Loaded(Ok(None)));
    post(&mut state, "Local only", 1);
    let Some(Operation::Save {
        expected: None,
        value,
    }) = binding.next(&mut state)
    else {
        panic!("write against validated absence");
    };
    // A second edit during the first commit must not receive that ACK.
    post(&mut state, "During write", 2);
    binding.finish(
        &mut state,
        Completion::Saved {
            value: value.clone(),
            committed: true,
        },
    );
    assert_eq!(
        state.bundled_comment_status(),
        Some(BundledCommentStatus::PendingSave)
    );
    let Some(Operation::Save {
        expected: Some(expected),
        value: latest,
    }) = binding.next(&mut state)
    else {
        panic!("next write is based on the exact prior commit");
    };
    assert_eq!(expected, value);
    binding.finish(
        &mut state,
        Completion::Saved {
            value: latest.clone(),
            committed: true,
        },
    );
    assert_eq!(
        state.bundled_comment_status(),
        Some(BundledCommentStatus::Saved)
    );
    let mut refreshed = load_source(SOURCE, Locale::EnUs).unwrap();
    let mut refresh = Binding::default();
    refresh.finish(&mut refreshed, Completion::Loaded(Ok(Some(latest))));
    assert_eq!(refreshed.review_comments(), state.review_comments());
    assert!(refreshed
        .review_comments()
        .iter()
        .all(|thread| thread.messages[0].author.name.is_empty()));

    assert!(serialize_save_payload(&state, SavePayloadTarget::Daemon { base_version: 1 }).is_err());
    assert_eq!(save_file_name(&state), "OpenPencil Starter Copy.op");
    let bytes = serialize_save_payload(&state, SavePayloadTarget::BrowserDownload).unwrap();
    assert!(!bytes.contains("Local only") && !bytes.contains("During write"));
    let copy = EditorState::from_document(op_pen_loader::load_canonical(&bytes).unwrap().value);
    assert!(!copy.read_only_canvas());
    assert!(copy.comments().is_empty());
    assert_eq!(copy.components.document_origins(&copy.doc).count(), 27);
    assert!(copy.is_editable(&NodeId::new("cat-action-demo")));
}

#[test]
fn bundled_library_comments_corrupt_refresh_and_conflict_do_not_install_a_write_baseline() {
    let mut state = load_source(SOURCE, Locale::EnUs).unwrap();
    let mut binding = Binding::default();
    binding.finish(&mut state, Completion::Loaded(Ok(Some("{".into()))));
    assert_eq!(
        state.bundled_comment_status(),
        Some(BundledCommentStatus::LoadFailed)
    );
    assert!(binding.next(&mut state).is_none());
    state.request_bundled_comment_refresh();
    assert!(matches!(binding.next(&mut state), Some(Operation::Load)));
    binding.finish(&mut state, Completion::Loaded(Ok(None)));
    post(&mut state, "Keep my unsaved draft", 3);
    let Some(Operation::Save { value, .. }) = binding.next(&mut state) else {
        panic!("pending write")
    };
    binding.finish(
        &mut state,
        Completion::Saved {
            value,
            committed: false,
        },
    );
    assert_eq!(
        state.bundled_comment_status(),
        Some(BundledCommentStatus::SaveFailed)
    );
    assert_eq!(
        state.review_comments()[0].messages[0].text,
        "Keep my unsaved draft"
    );
    assert!(binding.next(&mut state).is_none());
    state.request_bundled_comment_refresh();
    assert!(
        matches!(
            binding.next(&mut state),
            Some(Operation::Save { expected: None, .. })
        ),
        "a retry may compare only the original validated baseline"
    );
}

#[test]
fn bundled_library_local_edit_wins_over_refresh_in_flight_without_changing_its_baseline() {
    let mut state = load_source(SOURCE, Locale::EnUs).unwrap();
    let mut binding = Binding::default();
    binding.finish(&mut state, Completion::Loaded(Ok(None)));
    state.request_bundled_comment_refresh();
    assert!(matches!(binding.next(&mut state), Some(Operation::Load)));
    post(&mut state, "Preserve draft during refresh", 1);
    binding.finish(&mut state, Completion::Loaded(Ok(Some("{".into()))));
    assert!(matches!(
        binding.next(&mut state),
        Some(Operation::Save { expected: None, .. })
    ));
    assert_eq!(
        state.review_comments()[0].messages[0].text,
        "Preserve draft during refresh"
    );
}
