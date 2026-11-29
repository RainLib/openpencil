use super::WidgetHostNative;
use op_editor_ui::accessibility_regions::{
    composer_context_a11y as context, composer_model_a11y as model, PINNED_COMPOSER_ACTION_ID,
    RUN_SETTINGS_TRIGGER_ID,
};
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;

fn seed_available_model(host: &mut WidgetHostNative) {
    host.editor_state_mut()
        .chat
        .available_models
        .push(op_editor_core::ModelEntry::new(
            op_editor_core::AgentProvider::CodexCli,
            "gpt-5",
            "GPT-5",
        ));
}

#[test]
fn apply_send_ignores_chat_when_no_model_is_available() {
    let mut host = WidgetHostNative::new();
    // The expanded chat panel lives in the rail's Agent tab; anywhere
    // else the chat is composer-only, so put the rail on its home.
    host.editor_state_mut().editor_ui.enter_chat_tab();
    host.editor_state_mut()
        .chat
        .set_input_text("design a login page");

    assert!(!host.apply_send());
    assert_eq!(host.editor_state().chat.input.text(), "design a login page");
    assert!(host.editor_state().chat.messages.is_empty());
    assert!(host.editor_state().chat.pending_send.is_none());
}

#[test]
fn apply_send_queues_chat_when_model_is_available() {
    let mut host = WidgetHostNative::new();
    // The expanded chat panel lives in the rail's Agent tab; anywhere
    // else the chat is composer-only, so put the rail on its home.
    host.editor_state_mut().editor_ui.enter_chat_tab();
    seed_available_model(&mut host);
    host.editor_state_mut()
        .chat
        .set_input_text("design a login page");

    assert!(host.apply_send());
    assert_eq!(
        host.editor_state().chat.pending_send.as_deref(),
        Some("design a login page")
    );
}

#[test]
fn pinned_footer_keyboard_run_settings_preserves_selection_and_accesskit_sends_and_stops() {
    let (w, h) = (1280.0, 1130.0);
    let mut host = WidgetHostNative::new();
    host.last_viewport_w = w;
    host.last_viewport_h = h;
    seed_available_model(&mut host);
    let state = host.editor_state_mut();
    state.editor_ui.enter_chat_tab();
    state.editor_ui.comments.mode = true;
    state.editor_ui.reduced_motion = true;
    state.chat.set_input_text("Keep this draft");
    state.chat.focus_input_at_end(0);
    state.chat.move_draft_caret_to(5, false, 0);
    state.chat.move_draft_caret_to(9, true, 0);
    let original = state.chat.input.selection();
    let tab = |host: &mut WidgetHostNative| {
        assert_eq!(
            host.apply_editor_navigation_key("Tab", "Tab", None, (false, false, false), false),
            Some(true)
        );
    };
    for id in [context::TRIGGER, RUN_SETTINGS_TRIGGER_ID] {
        tab(&mut host);
        assert_eq!(host.accessibility_tree_update(w, h).focus.0, id);
    }
    let tree = host.accessibility_tree_update(w, h);
    let run = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == RUN_SETTINGS_TRIGGER_ID)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert_eq!(
        [run.x0, run.y0, run.x1, run.y1],
        [235.0, 1089.5, 262.0, 1113.5]
    );
    assert!(host.apply_a11y_action(RUN_SETTINGS_TRIGGER_ID, false));
    assert!(host.editor_state().editor_ui.parallel_agents_picker_open);
    assert!(host.editor_state().chat.pending_send.is_none());
    assert!(host.apply_escape());
    assert_eq!(host.editor_state().chat.input.selection(), original);
    assert_eq!(host.editor_state().chat.input.text(), "Keep this draft");

    // Trusted local state only; launching a transport belongs to DesktopApp.
    for id in [
        context::TRIGGER,
        RUN_SETTINGS_TRIGGER_ID,
        model::TRIGGER,
        PINNED_COMPOSER_ACTION_ID,
    ] {
        tab(&mut host);
        assert_eq!(host.accessibility_tree_update(w, h).focus.0, id);
    }
    assert!(host.apply_a11y_action(PINNED_COMPOSER_ACTION_ID, false));
    assert_eq!(
        host.editor_state().chat.pending_send.as_deref(),
        Some("Keep this draft")
    );
    let tree = host.accessibility_tree_update(w, h);
    let stop = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == PINNED_COMPOSER_ACTION_ID)
        .unwrap()
        .1
        .bounds()
        .unwrap();
    assert_eq!(
        [stop.x0, stop.y0, stop.x1, stop.y1],
        [355.0, 1091.5, 375.0, 1111.5]
    );
    assert!(host.apply_a11y_action(PINNED_COMPOSER_ACTION_ID, false));
    assert!(host.editor_state().chat.pending_stop_chat);
}

#[test]
fn shift_enter_and_paste_keep_composer_lines_without_queuing_a_send() {
    let mut host = WidgetHostNative::new();
    seed_available_model(&mut host);
    host.editor_state_mut().chat.focused = true;
    host.editor_state_mut().chat.set_input_text("A");
    assert!(host.apply_enter(true));
    assert!(host.apply_input_paste("B\r\nC\rD"));
    let chat = &host.editor_state().chat;
    assert_eq!(chat.input.text(), "A\nB\nC\nD");
    assert!(chat.pending_send.is_none());
    assert!(chat.messages.is_empty());
}

#[test]
fn chat_collapse_click_stays_expanded_while_streaming_like_ts() {
    let mut host = WidgetHostNative::new();
    // The expanded chat panel lives in the rail's Agent tab; anywhere
    // else the chat is composer-only, so put the rail on its home.
    host.editor_state_mut().editor_ui.enter_chat_tab();
    host.editor_state_mut()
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
        !host.editor_state().chat.is_minimized(),
        "TS immediately reopens a minimized chat while a response is streaming"
    );
}
