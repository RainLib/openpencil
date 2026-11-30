use super::*;

#[test]
fn accepts_only_trigger_span_and_leaves_an_interior_utf8_draft_editable() {
    let mut chat = ChatState::default();
    chat.set_input_text("先 make  later");
    chat.focus_input_at_end(1);
    chat.set_input_caret("先 make ".len(), 2);
    chat.insert_input_text("/", 3);
    chat.insert_input_text("dash", 4);
    assert_eq!(
        chat.mention_query().map(|(menu, q)| (menu.kind, q)),
        Some((MentionKind::Skill, "dash"))
    );
    assert!(chat.accept_mention(
        MentionChoice::Skill(ChatSkillRef::Bundled("dashboard".into())),
        5
    ));
    assert_eq!(chat.input.text(), "先 make  later");
    assert_eq!(chat.input_caret(), "先 make ".len());
    chat.insert_input_text("a board", 6);
    assert_eq!(chat.input.text(), "先 make a board later");
}

#[test]
fn escape_closes_only_the_picker_and_email_does_not_open_it() {
    let mut chat = ChatState::default();
    chat.focus_input_at_end(1);
    chat.insert_input_text("contact a", 2);
    chat.insert_input_text("@", 3);
    assert!(chat.mention_query().is_none());
    chat.insert_input_text("example.test ", 4);
    chat.insert_input_text("/", 5);
    assert!(chat.mention_query().is_some());
    assert!(chat.close_mention_menu());
    assert!(chat.focused);
    assert_eq!(chat.input.text(), "contact a@example.test /");
    chat.insert_input_text("literal", 6);
    assert!(chat.mention_query().is_none());
}

#[test]
fn ime_hides_suggestions_until_commit_and_file_pick_keeps_draft() {
    let mut chat = ChatState::default();
    chat.focus_input_at_end(1);
    chat.insert_input_text("draft ", 2);
    chat.insert_input_text("@", 3);
    assert!(chat.set_draft_preedit("sh", 0, 2, 4));
    assert!(chat.mention_query().is_none());
    assert!(!chat.accept_mention(MentionChoice::FileChooser, 5));
    assert!(chat.commit_draft_preedit("字体", 6));
    assert_eq!(chat.mention_query().map(|(_, q)| q), Some("字体"));
    assert!(chat.accept_mention(MentionChoice::Font("字体测试".into()), 7));
    chat.insert_input_text("@", 8);
    assert!(chat.accept_mention(MentionChoice::FileChooser, 9));
    assert!(chat.pending_attachment_pick && chat.pending_any_attachment_pick);
    assert_eq!(chat.input.text(), "draft ");
    assert!(chat.pending_send.is_none());
}

#[test]
fn send_snapshots_selected_context_without_putting_it_in_author_text() {
    let mut chat = ChatState::default();
    chat.focus_input_at_end(1);
    chat.open_skill_menu(2);
    let skill = ChatSkillRef::Installed {
        id: "fixture-id".into(),
        name: "fixture-skill".into(),
    };
    chat.accept_mention(MentionChoice::Skill(skill.clone()), 3);
    chat.insert_input_text("@", 4);
    chat.accept_mention(MentionChoice::Font("Fixture Sans".into()), 5);
    chat.insert_input_text("Synthetic draft", 6);
    assert!(chat.begin_send());
    assert_eq!(chat.draft_context, ChatTurnContext::default());
    assert_eq!(chat.messages[0].content, "Synthetic draft");
    let turn = chat.take_pending_turn().expect("the send was queued");
    assert_eq!(turn.context.skill, Some(skill));
    assert_eq!(turn.context.font_families, ["Fixture Sans"]);
    assert_eq!(chat.messages[0].context, turn.context);
    chat.set_input_text("Next draft");
    assert!(chat.begin_send());
    assert_eq!(
        chat.take_pending_turn().unwrap().context,
        ChatTurnContext::default()
    );
}
