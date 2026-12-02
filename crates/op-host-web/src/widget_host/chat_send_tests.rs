use super::WidgetHost;
use op_editor_core::chat::{AgentProvider, ChatAttachment, ChatRole, ModelEntry};
use op_editor_ui::Point2D;

#[test]
fn send_allows_attachment_only_chat_turn() {
    let mut host = WidgetHost::new();
    host.editor_state.chat.focused = true;
    host.editor_state
        .chat
        .available_models
        .push(ModelEntry::new(AgentProvider::CodexCli, "gpt-5", "GPT-5"));
    assert!(host.editor_state.chat.add_attachment(ChatAttachment {
        name: "reference.png".into(),
        media_type: "image/png".into(),
        data: vec![1, 2, 3],
    }));

    assert!(host.apply_send());

    let messages = &host.editor_state.chat.messages;
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, ChatRole::User);
    assert_eq!(messages[0].content, "");
    assert_eq!(messages[0].images.len(), 1);
    assert_eq!(messages[1].role, ChatRole::Assistant);
}

#[test]
fn composer_context_plus_requires_explicit_attachment_choice() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.home.hide();
    host.editor_state.editor_ui.sidebar_open = false;
    let viewport_w = 1440.0;
    let viewport_h = 900.0;
    let chat_rect = host
        .ai_chat_rect(viewport_w, viewport_h)
        .expect("chat panel visible");

    let panel = op_editor_ui::widgets::AIChatPlaceholder::from_editor(&host.editor_state);
    let plus = (0..chat_rect.size.x as i32)
        .map(|x| {
            Point2D::new(
                chat_rect.origin.x + x as f32,
                chat_rect.origin.y + chat_rect.size.y - 19.0,
            )
        })
        .find(|point| {
            panel.hit_test(chat_rect, *point)
                == Some(op_editor_ui::widgets::AIChatHit::ToggleComposerContext)
        })
        .expect("floating Add to context trigger");

    assert!(host.apply_press(plus.x, plus.y, viewport_w, viewport_h));
    assert!(!host.editor_state.chat.pending_attachment_pick);
    assert!(op_editor_ui::accessibility_regions::composer_context_a11y::open(&host.editor_state));
    assert!(host.apply_enter(false));
    assert!(!host.editor_state.chat.pending_attachment_pick);
    assert!(host.apply_press(
        plus.x + 100.0,
        chat_rect.origin.y + chat_rect.size.y - 141.0,
        viewport_w,
        viewport_h
    ));
    assert!(host.editor_state.chat.pending_attachment_pick);
    assert!(host.editor_state.chat.pending_send.is_none());
}

#[test]
fn composer_card_send_click_opens_the_agent_tab() {
    let mut host = WidgetHost::new();
    host.editor_state
        .chat
        .available_models
        .push(ModelEntry::new(AgentProvider::CodexCli, "gpt-5", "GPT-5"));
    host.editor_state.chat.set_input_text("design a login page");
    // The default rail shows Layers, so the chat is the composer-only
    // card at the canvas floor.
    assert!(host.editor_state.editor_ui.chat_composer_only());
    let card = host
        .ai_chat_rect(1200.0, 800.0)
        .expect("composer card visible");
    let send = Point2D::new(
        card.origin.x + card.size.x - 28.0,
        card.origin.y + card.size.y - 19.0,
    );

    assert!(host.apply_click(send.x, send.y, 1200.0, 800.0));

    // A send from the card starts a conversation, and a conversation
    // lives in the rail's Agent tab — the click hands the user there so
    // the reply does not stream somewhere they cannot see.
    assert_eq!(
        host.editor_state.editor_ui.slides_panel.tab,
        op_editor_core::LeftPanelTab::Chat,
        "the send must land the user in the Agent tab"
    );
    assert!(!host.editor_state.editor_ui.chat_composer_only());
    assert_eq!(
        host.editor_state.chat.pending_send.as_deref(),
        Some("design a login page")
    );
}

#[test]
fn composer_card_enter_send_opens_the_agent_tab() {
    let mut host = WidgetHost::new();
    host.editor_state
        .chat
        .available_models
        .push(ModelEntry::new(AgentProvider::CodexCli, "gpt-5", "GPT-5"));
    host.editor_state.chat.set_input_text("design a login page");
    assert!(host.editor_state.editor_ui.chat_composer_only());

    assert!(host.apply_send());

    // Same contract as the card's Send button: the Enter-key send moves
    // the user to the rail's Agent tab, where the reply is.
    assert_eq!(
        host.editor_state.editor_ui.slides_panel.tab,
        op_editor_core::LeftPanelTab::Chat,
        "the Enter send must land the user in the Agent tab"
    );
    assert!(!host.editor_state.editor_ui.chat_composer_only());
    assert_eq!(
        host.editor_state.chat.pending_send.as_deref(),
        Some("design a login page")
    );
}
