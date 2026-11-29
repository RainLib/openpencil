use super::WidgetHost;

#[test]
fn the_composer_card_header_pins_the_chat_into_the_agent_rail() {
    let mut host = WidgetHost::new();
    let viewport_w = 1200.0;
    let viewport_h = 800.0;
    // The composer-only card's slim header only exists while the input
    // is focused.
    host.editor_state.chat.focused = true;
    let before = host
        .ai_chat_rect(viewport_w, viewport_h)
        .expect("composer card visible");
    let x = before.origin.x + before.size.x - 16.0 - 50.0 + 9.0;
    let y = before.origin.y + 17.0;

    assert!(host.apply_click(x, y, viewport_w, viewport_h));

    // RETIRED BEHAVIOUR (maximize): the old floating panel's maximize
    // glyph blew the panel up over the canvas region. On the rail-merge
    // contract the composer card has no maximize — both header glyphs
    // mean "open the conversation", and the conversation's one home is
    // the rail's Agent tab. What "expands" means now: the rail switches
    // to the Agent tab and the chat rect becomes the rail body — the
    // `PinnedChat::At` branch — which is strictly taller than the card.
    assert_eq!(
        host.editor_state.editor_ui.slides_panel.tab,
        op_editor_core::LeftPanelTab::Chat,
        "the card header's one meaning is: take me to the Agent tab"
    );
    assert!(
        !host.editor_state.editor_ui.chat_composer_only(),
        "the rail now shows the conversation"
    );
    assert!(!host.editor_state.chat.maximized);
    let after = host
        .ai_chat_rect(viewport_w, viewport_h)
        .expect("pinned chat panel visible");
    let pinned = match op_editor_ui::widgets::host_canvas_geometry::pinned_chat(
        &host.editor_state,
        viewport_w,
        viewport_h,
    ) {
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
fn pinned_chat_has_identical_bounds_and_focus_for_keyboard_and_accesskit() {
    use op_editor_ui::accessibility_regions::{PINNED_CHAT_EXPAND_ID, PINNED_CHAT_SESSIONS_ID};
    use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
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
    assert_eq!(expanded.origin, before.origin);
    assert_eq!(expanded.size.x, 820.0);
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
