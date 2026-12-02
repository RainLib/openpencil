use super::WidgetHost;

#[test]
fn the_draft_keeps_its_geometry_until_chat_is_explicitly_opened() {
    use op_editor_ui::widgets::AIChatPlaceholder;
    let mut host = WidgetHost::new();
    let (w, h) = (1200.0, 800.0);
    host.editor_state.editor_ui.locale = op_editor_core::Locale::EnUs;
    let before = host.ai_chat_rect(w, h).expect("composer card visible");
    let text = AIChatPlaceholder::from_editor(&host.editor_state).input_text_rect(before);
    let point = text.origin + text.size * 0.5;
    assert!(host.apply_press(point.x, point.y, w, h));
    assert!(host.editor_state.chat.focused);
    assert_eq!(host.ai_chat_rect(w, h), Some(before));
    assert!(host.apply_paste_text("Keep me"));
    assert_eq!(host.ai_chat_rect(w, h), Some(before));
    assert!(host.apply_escape());
    assert_eq!(host.ai_chat_rect(w, h), Some(before));
    assert_eq!(host.editor_state.chat.input.text(), "Keep me");
    assert!(host.editor_state.editor_ui.chat_composer_only());

    let tree = host.accessibility_tree_update(w, h);
    let (chat_tab, _) = tree
        .nodes
        .iter()
        .find(|(id, _)| {
            use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
            op_editor_ui::workspace_accessibility::control_for_id(id.0)
                == Some(ChromeControl::WorkspaceTab(
                    op_editor_core::LeftPanelTab::Chat,
                ))
        })
        .expect("the rail exposes a separate Chat button");
    assert!(host.apply_a11y_action(chat_tab.0, false));
    assert_eq!(
        host.editor_state.editor_ui.slides_panel.tab,
        op_editor_core::LeftPanelTab::Chat
    );
    assert!(
        !host.editor_state.editor_ui.chat_composer_only(),
        "the rail now shows the conversation"
    );
    assert!(!host.editor_state.chat.maximized);
    assert_eq!(host.editor_state.chat.input.text(), "Keep me");
    let after = host.ai_chat_rect(w, h).expect("pinned chat panel visible");
    let pinned =
        match op_editor_ui::widgets::host_canvas_geometry::pinned_chat(&host.editor_state, w, h) {
            Some(op_editor_ui::widgets::host_canvas_geometry::PinnedChat::At(rect)) => rect,
            other => panic!("the Agent tab must pin the chat into the rail, got {other:?}"),
        };
    assert_eq!(after, pinned, "the chat rect IS the pinned rail body");
    assert!(after.size.y > before.size.y);
}

#[test]
fn floating_maximize_flag_cannot_change_pinned_chat_geometry() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.enter_chat_tab();
    let before = host
        .ai_chat_rect(1200.0, 800.0)
        .expect("pinned chat visible");
    host.editor_state.chat.maximized = true;
    let after = host
        .ai_chat_rect(1200.0, 800.0)
        .expect("pinned chat still visible");
    assert_eq!(
        after, before,
        "the retired floating maximize flag cannot move the rail"
    );
    let column = host.layer_panel_rect(1200.0, 800.0);
    assert_eq!(after.origin.x, column.origin.x);
    assert_eq!(after.size.x, column.size.x);
}

#[test]
fn pinned_footer_context_and_model_reuse_the_real_draft_at_820() {
    use op_editor_core::{chat::ChatAttachment, Locale};
    use op_editor_ui::accessibility_regions::{
        composer_context_a11y as context, composer_model_a11y as model, PINNED_CHAT_EXPAND_ID,
        PINNED_COMPOSER_ACTION_ID,
    };
    use op_editor_ui::widgets::AIChatPlaceholder;
    let (w, h) = (820.0, 900.0);
    let mut host = WidgetHost::new();
    let state = &mut host.editor_state;
    state.editor_ui.enter_chat_tab();
    state.editor_ui.locale = Locale::EnUs;
    state.chat.set_input_text("BeforeAfter");
    state.chat.focus_input_at_end(0);
    state.chat.move_draft_caret_to(6, false, 0);
    assert!(state.chat.add_attachment(ChatAttachment {
        name: "local-ref.txt".into(),
        media_type: "text/plain".into(),
        data: vec![1],
    }));
    let instance = state.chat.instance_id();
    let dock = host.ai_chat_rect(w, h).unwrap();
    let tree = host.accessibility_tree_update(w, h);
    let plus = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == context::TRIGGER)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert_eq!(
        [plus.x0, plus.y0, plus.x1, plus.y1],
        [15.0, 859.5, 39.0, 883.5]
    );
    assert!(host.apply_press(27.0, 871.5, w, h));
    assert!(context::open(&host.editor_state));
    assert!(!host.editor_state.chat.pending_attachment_pick);
    let tree = host.accessibility_tree_update(w, h);
    for (label, disabled) in [("Choose a style", false), ("Pick a skill", true)] {
        let node = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap();
        assert_eq!(node.1.is_disabled(), disabled);
    }
    let attachment = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Add image or file"))
        .unwrap()
        .0;
    assert!(host.apply_a11y_action(attachment.0, false));
    assert!(std::mem::take(
        &mut host.editor_state.chat.pending_attachment_pick
    ));
    assert_eq!(host.editor_state.chat.input.caret(), 6);

    assert!(host.apply_a11y_action(PINNED_CHAT_EXPAND_ID, false));
    let expanded = host.ai_chat_rect(w, h).unwrap();
    assert!(expanded.size.x > dock.size.x);
    let tree = host.accessibility_tree_update(w, h);
    let expanded_plus = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == context::TRIGGER)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert_eq!(expanded_plus.size(), plus.size());
    let point = op_editor_ui::Point2D::new(
        ((expanded_plus.x0 + expanded_plus.x1) * 0.5) as f32,
        ((expanded_plus.y0 + expanded_plus.y1) * 0.5) as f32,
    );
    assert!(expanded.contains(point));
    assert_eq!(
        AIChatPlaceholder::from_editor(&host.editor_state).hit_test(expanded, point),
        Some(op_editor_ui::widgets::AIChatHit::ToggleComposerContext)
    );
    assert!(host.apply_press(point.x, point.y, w, h));
    assert!(context::open(&host.editor_state));
    assert_eq!(
        host.apply_editor_navigation_key("Escape", "Escape", None, (false, false, false), false),
        Some(true)
    );
    assert!(!context::open(&host.editor_state));
    assert!(tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == PINNED_COMPOSER_ACTION_ID)
        .unwrap()
        .1
        .is_disabled());
    assert!(!host.apply_a11y_action(PINNED_COMPOSER_ACTION_ID, false));
    assert!(host.apply_a11y_action(model::TRIGGER, false));
    let tree = host.accessibility_tree_update(w, h);
    assert_eq!(tree.focus.0, model::SEARCH);
    assert_eq!(
        tree.nodes
            .iter()
            .find(|(id, _)| id.0 == model::TRIGGER)
            .unwrap()
            .1
            .description(),
        Some("No models connected")
    );
    assert!(host.apply_paste_text("does not belong in the draft"));
    assert_eq!(host.editor_state.chat.input.text(), "BeforeAfter");
    assert_eq!(
        host.apply_editor_navigation_key("Escape", "Escape", None, (false, false, false), true),
        Some(true)
    );
    // Browser IME commits use the same paste route.
    assert!(host.apply_paste_text("雪"));
    assert_eq!(host.editor_state.chat.input.text(), "Before雪After");
    let text = AIChatPlaceholder::from_editor(&host.editor_state).input_text_rect(expanded);
    let tree = host.accessibility_tree_update(w, h);
    let chip = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Remove local-ref.txt"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert!(chip.y1 <= f64::from(text.origin.y));
    assert!(host.apply_press(
        ((chip.x0 + chip.x1) * 0.5) as f32,
        ((chip.y0 + chip.y1) * 0.5) as f32,
        w,
        h
    ));
    assert!(host.editor_state.chat.pending_attachments.is_empty());
    assert_eq!(host.editor_state.chat.instance_id(), instance);
    assert!(host.editor_state.chat.pending_send.is_none());
    assert!(host.editor_state.chat.messages.is_empty());
}

#[test]
fn pinned_chat_has_identical_bounds_and_focus_for_keyboard_and_accesskit() {
    use op_editor_ui::accessibility_regions::{PINNED_CHAT_EXPAND_ID, PINNED_CHAT_SESSIONS_ID};
    let mut host = WidgetHost::new();
    let state = &mut host.editor_state;
    state.editor_ui.enter_chat_tab();
    state.editor_ui.comments.mode = true;
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.chat.title = "Existing thread".into();
    state.chat.set_input_text("draft without sending");
    state.chat.focus_input_at_end(0);
    let instance = state.chat.instance_id();
    let camera = state.viewport;
    let (w, h) = (1280.0, 1130.0);
    let before = host.ai_chat_rect(w, h).unwrap();
    let tree = host.accessibility_tree_update(w, h);
    let bounds = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == PINNED_CHAT_EXPAND_ID)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert_eq!(
        [bounds.x0, bounds.y0, bounds.x1, bounds.y1],
        [346.0, 106.5, 374.0, 134.5]
    );
    assert_eq!(
        host.apply_editor_navigation_key("Tab", "Tab", None, (false, true, false), true),
        Some(true)
    );
    assert_eq!(
        host.accessibility_tree_update(w, h).focus.0,
        PINNED_CHAT_EXPAND_ID
    );
    assert_eq!(
        host.apply_editor_navigation_key("Enter", "Enter", None, (false, false, false), false),
        Some(true)
    );
    let expanded = host.ai_chat_rect(w, h).unwrap();
    assert_eq!(
        expanded,
        op_editor_ui::widgets::editor_workspace::expanded_conversation_rect(w, h)
    );
    assert_eq!(expanded.size.x, 720.0);
    assert_eq!(
        host.accessibility_tree_update(w, h).focus.0,
        PINNED_CHAT_EXPAND_ID
    );
    assert!(host.apply_a11y_action(PINNED_CHAT_EXPAND_ID, false));
    assert_eq!(host.ai_chat_rect(w, h), Some(before));
    assert_eq!(host.editor_state.chat.instance_id(), instance);
    assert_eq!(host.editor_state.chat.input.text(), "draft without sending");
    assert_eq!(host.editor_state.viewport, camera);
    assert!(host.editor_state.chat.pending_send.is_none());

    assert!(host.apply_a11y_action(PINNED_CHAT_SESSIONS_ID, false));
    let tree = host.accessibility_tree_update(w, h);
    assert_eq!(tree.focus.0, PINNED_CHAT_SESSIONS_ID);
    let (new_chat, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("New chat"))
        .unwrap();
    assert!(host.apply_a11y_action(new_chat.0, false));
    assert_eq!(host.editor_state.chat.tab_count(), 2);
    assert!(
        !host.apply_a11y_action(new_chat.0, false),
        "dismissed menu rejects a stale action"
    );
    assert!(host.apply_a11y_action(PINNED_CHAT_SESSIONS_ID, false));
    let tree = host.accessibility_tree_update(w, h);
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("AI chat · Existing thread"))
        .unwrap();
    let tab = node.bounds().unwrap();
    assert!(host.apply_press((tab.x0 + 10.0) as f32, (tab.y0 + 8.0) as f32, w, h));
    assert_eq!(host.editor_state.chat.instance_id(), instance);
    assert_eq!(host.editor_state.chat.input.text(), "draft without sending");
    assert!(host.apply_a11y_action(PINNED_CHAT_SESSIONS_ID, false));
    let tree = host.accessibility_tree_update(w, h);
    let (close, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Close · New chat"))
        .unwrap();
    assert!(host.apply_a11y_action(close.0, false));
    assert_eq!(host.editor_state.editor_ui.pending_close_chat_tab, Some(1));
}

#[test]
fn vscode_embed_has_no_chat_rect() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.embed = op_editor_core::EmbedHost::VsCode;
    assert!(host.ai_chat_rect(1600.0, 1000.0).is_none());
}

#[test]
fn ai_chat_collapse_click_stays_expanded_while_streaming_like_ts() {
    let mut host = WidgetHost::new();
    host.editor_state
        .chat
        .messages
        .push(op_editor_core::ChatMessage::assistant_streaming());
    let viewport_w = 1200.0;
    let viewport_h = 800.0;
    let rect = host
        .ai_chat_rect(viewport_w, viewport_h)
        .expect("chat panel visible");

    assert!(host.apply_click(
        rect.origin.x + 18.0,
        rect.origin.y + 16.0,
        viewport_w,
        viewport_h
    ));

    assert!(
        !host.editor_state.chat.is_minimized(),
        "TS immediately reopens a minimized chat while a response is streaming"
    );
}
