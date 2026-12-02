use super::*;

const A: &str = "r110-a";
const B: &str = "r110-b";

fn editor() -> EditorState {
    let doc = jian_ops_schema::load_str(include_str!(
        "../../../../docs/testing/r110-draft-context/fixture.op"
    ))
    .unwrap()
    .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state
}

fn select(state: &mut EditorState, id: &str) {
    state.set_single_selection(NodeId::new(id));
    state.sync_chat_draft_layers(0);
}

#[test]
fn files_fonts_and_skill_share_the_inline_caret_and_keep_their_turn_payloads() {
    use crate::chat::composer_mentions::MentionChoice;

    let mut state = editor();
    state.editor_ui.sidebar_open = true;
    state.sync_chat_draft_layers(1);
    let chat = state.chat.active_mut();
    chat.focus_input_at_end(2);
    let file = ChatAttachment {
        name: "officecli-workspace.pen".into(),
        media_type: "application/json".into(),
        data: b"{}".to_vec(),
    };
    assert!(chat.add_attachment(file.clone()));
    assert!(chat.insert_input_text("1312\n字1", 3));
    let before_last_digit = 1 + "1312\n字".len();
    chat.move_draft_caret_to(before_last_digit, false, 4);
    assert!(chat.add_attachment(file.clone()));
    assert_eq!(chat.draft_layer_atoms()[1].offset, before_last_digit);
    assert_eq!(chat.pending_attachments, [file.clone(), file.clone()]);
    assert!(chat.backspace_input(5));
    assert_eq!(chat.pending_attachments, [file.clone()]);
    assert_eq!(chat.input.text(), "1312\n字1");
    assert!(chat.undo_draft(false, 6));
    assert_eq!(chat.pending_attachments, [file.clone(), file]);

    assert!(chat.insert_input_text("@", 7)); // Immediately after the second file.
    assert!(chat.accept_mention(MentionChoice::Font("Archivo".into()), 8));
    chat.open_skill_menu(9);
    let skill = ChatSkillRef::Bundled("dashboard".into());
    assert!(chat.accept_mention(MentionChoice::Skill(skill.clone()), 10));
    assert_eq!(
        chat.draft_layer_atoms()
            .iter()
            .map(|atom| atom.offset)
            .collect::<Vec<_>>(),
        [
            0,
            before_last_digit,
            before_last_digit + 1,
            before_last_digit + 2
        ],
    );
    assert!(chat.begin_send());
    let turn = chat.take_pending_turn().unwrap();
    assert_eq!(turn.prompt, "1312\n字1");
    assert_eq!(turn.context.font_families, ["Archivo"]);
    assert_eq!(turn.context.skill, Some(skill));
    assert_eq!(chat.pending_attachments.len(), 2);
    assert!(chat.draft_layer_atoms().is_empty());
}

#[test]
fn suppress_same_selection_after_backspace_and_reattach_on_real_change() {
    let mut state = editor();
    let author = serde_json::to_vec(&state.doc).unwrap();
    select(&mut state, A);
    state.chat.focus_input_at_end(10);
    assert_eq!(state.chat.draft_selection(), Selection::caret(1));
    assert_eq!(state.chat.input.caret(), 0);
    assert!(!state.chat.delete_forward_input(11));
    assert!(state.chat.backspace_input(12));
    assert!(state.chat.focused);
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![]));
    assert_eq!(state.selection.set, [NodeId::new(A)]);
    select(&mut state, A);
    assert!(!state.chat.backspace_input(13));
    assert!(state.chat.draft_layer_atoms().is_empty());

    state.clear_selection();
    state.sync_chat_draft_layers(14);
    select(&mut state, A);
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![NodeId::new(A)]));
    assert_eq!(state.chat.draft_selection(), Selection::caret(1));
    assert_eq!(serde_json::to_vec(&state.doc).unwrap(), author);
    assert!(!state.is_dirty());
}

#[test]
fn live_tail_follows_selection_but_pinned_objects_keep_identity_and_order() {
    let mut state = editor();
    select(&mut state, A);
    state.chat.focus_input_at_end(1);
    state.chat.insert_input_text(" 尾🙂", 2);
    state.clear_selection();
    state.sync_chat_draft_layers(3);
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![NodeId::new(A)]));
    select(&mut state, B);
    let offsets: Vec<_> = state
        .chat
        .draft_layer_atoms()
        .iter()
        .map(|atom| atom.offset)
        .collect();
    assert_eq!(offsets, [0, 1 + " 尾🙂".len()]);

    let canvas = state.selection.clone();
    state.select_chat_draft_layer(0, 4);
    assert_eq!(
        state.chat.draft_selection(),
        Selection {
            anchor: 0,
            focus: 1
        }
    );
    assert_eq!(state.chat.selected_input_text(), None);
    assert!(state.chat.backspace_input(5));
    assert_eq!(state.chat.input.text(), " 尾🙂");
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![NodeId::new(B)]));
    assert_eq!(state.selection, canvas);
    assert!(state.chat.undo_draft(false, 6));
    assert_eq!(
        state.chat.staged_layer_ids(),
        Some(vec![NodeId::new(A), NodeId::new(B)])
    );
    assert_eq!(state.selection, canvas);
    assert!(state.chat.undo_draft(true, 7));
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![NodeId::new(B)]));
    assert!(state.chat.focused);
}

#[test]
fn ordinary_backspace_select_all_and_ime_use_plain_byte_offsets() {
    let mut state = editor();
    state.chat.set_input_text("déf🙂x");
    select(&mut state, A);
    state.toggle_selection(NodeId::new(B));
    state.sync_chat_draft_layers(0);
    state.chat.focus_input_at_end(1);
    state.chat.move_draft_caret_to("dé".len(), false, 2);
    assert!(state.chat.backspace_input(3));
    assert_eq!(state.chat.input.text(), "df🙂x");
    assert_eq!(state.chat.draft_layer_atoms()[0].offset, "df🙂x".len());
    assert_eq!(
        state.chat.draft_layer_atoms()[0].ids,
        [NodeId::new(A), NodeId::new(B)]
    );

    state.chat.select_all_input(4);
    assert_eq!(state.chat.selected_input_text(), Some("df🙂x"));
    assert!(state.chat.set_draft_preedit("中文", 0, "中文".len(), 5));
    assert_eq!(state.chat.input.text(), "df🙂x", "preedit is not durable");
    assert_eq!(state.chat.input.effective_text(), "中文");
    assert!(state.chat.commit_draft_preedit("中文", 6));
    assert_eq!(state.chat.draft_end(), "中文".len());
    assert_eq!(state.chat.input.caret(), "中文".len());
    assert!(state.chat.undo_draft(false, 7));
    assert_eq!(state.chat.selected_input_text(), Some("df🙂x"));
    assert!(state.chat.backspace_input(8));
    assert!(state.chat.input.text().is_empty());
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![]));
    assert_eq!(state.selection.set, [NodeId::new(A), NodeId::new(B)]);
}

#[test]
fn draft_history_rebases_live_context_and_is_owned_by_its_tab() {
    let mut state = editor();
    select(&mut state, A);
    state.chat.focus_input_at_end(1);
    state.chat.insert_input_text("tail", 2);
    select(&mut state, B);
    assert!(state.chat.undo_draft(false, 3));
    assert!(state.chat.input.text().is_empty());
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![NodeId::new(B)]));
    assert!(state.chat.undo_draft(true, 4));
    state.chat.new_tab();
    state.sync_chat_draft_layers(5);
    assert_eq!(state.chat.staged_layer_ids(), Some(vec![NodeId::new(B)]));
    assert!(!state.chat.undo_draft(false, 6));
    state.chat.switch_to(0);
    state.sync_chat_draft_layers(7);
    assert_eq!(state.chat.input.text(), "tail");
    assert_eq!(
        state.chat.staged_layer_ids(),
        Some(vec![NodeId::new(A), NodeId::new(B)])
    );
    let replacement = state.doc.clone();
    state.replace_document(replacement);
    assert_eq!(state.chat.input.text(), "tail");
    assert!(state.chat.draft_layer_atoms().is_empty());
}

#[test]
fn native_request_snapshot_does_not_recover_a_removed_target_from_the_canvas() {
    let mut state = editor();
    select(&mut state, A);
    state.chat.focus_input_at_end(1);
    assert!(state.chat.backspace_input(2));
    assert!(state.chat.insert_input_text("authored 文", 3));
    assert!(state.chat.begin_send());
    let turn = state.chat.take_pending_turn().unwrap();
    assert_eq!(turn.prompt, "authored 文");
    assert_eq!(turn.layer_targets, Some(vec![]));
    assert!(turn.selected_ids(&state.selection).is_empty());
    let original = serde_json::to_vec(&state.doc).unwrap();
    let snapshot =
        crate::request_snapshot::chat_turn_snapshot(&mut state, turn.layer_targets.as_deref());
    assert!(snapshot.selection.is_empty());
    assert_eq!(state.selection.set, [NodeId::new(A)]);
    assert_eq!(serde_json::to_vec(&snapshot.doc).unwrap(), original);
    assert_eq!(serde_json::to_vec(&state.doc).unwrap(), original);
}
