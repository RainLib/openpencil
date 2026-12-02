use super::support::{seed_available_model, PanelPaintBackend};
use crate::widgets::{
    ai_chat_pinned_composer as footer,
    chat_click_flow::{apply_chat_hit, ChatClickStep},
    editor_composer_card as card,
    host_canvas_geometry::{pinned_chat, PinnedChat},
    AIChatHit, AIChatPlaceholder, PaintCx,
};
use crate::{Color, Point2D, Rect};
use op_editor_core::{
    chat::ChatAttachment, host_escape_transitions::escape_chat_focus, ChatMessage, EditorState,
    LeftPanelTab, Locale, NodeId,
};

fn dock(state: &EditorState, (w, h): (f32, f32)) -> Rect {
    match pinned_chat(state, w, h).unwrap() {
        PinnedChat::At(rect) => rect,
        PinnedChat::EditorComposer(dock) => dock.rect(&AIChatPlaceholder::from_editor(state)),
        other => panic!("expected professional composer: {other:?}"),
    }
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

fn targets(panel: &AIChatPlaceholder<'_>, dock: Rect) -> [Rect; 4] {
    let footer::Footer {
        add,
        run,
        model,
        action,
        ..
    } = footer::footer(panel, dock).unwrap();
    [add, run, model, action]
}

fn paint(panel: &AIChatPlaceholder<'_>, dock: Rect) -> PanelPaintBackend {
    let mut backend = PanelPaintBackend::default();
    card::paint(
        panel,
        &mut PaintCx {
            backend: &mut backend,
        },
        dock,
    );
    backend
}

#[test]
fn professional_composer_focus_ime_escape_and_wrapping_keep_one_surface() {
    for viewport in [(820.0, 900.0), (1298.0, 1029.0)] {
        for (sidebar, tab) in [
            (false, LeftPanelTab::Layers),
            (true, LeftPanelTab::Layers),
            (true, LeftPanelTab::Chat),
        ] {
            let mut state = EditorState::new();
            state.editor_ui.locale = Locale::EnUs;
            state.editor_ui.reduced_motion = true;
            state.editor_ui.sidebar_open = sidebar;
            if tab == LeftPanelTab::Chat {
                state.editor_ui.enter_chat_tab();
            }
            state.editor_ui.sample_editor_chrome(0);
            let area = dock(&state, viewport);
            let cold = AIChatPlaceholder::from_editor(&state);
            let layout = card::layout(&cold, area);
            let initial_footer = targets(&cold, area);
            let initial_paint = paint(&cold, area);
            assert_eq!(layout.surface.size.y, if sidebar { 91.0 } else { 44.0 });
            assert_eq!(
                initial_paint.round_rects[0],
                (
                    layout.surface,
                    if sidebar { 20.0 } else { 22.0 },
                    Color::rgb_u8(39, 39, 42)
                )
            );
            assert!(initial_paint
                .texts
                .iter()
                .any(|(label, ..)| label == &cold.label_input_placeholder));
            assert!(initial_footer
                .windows(2)
                .all(|tiles| tiles[0].origin.x + tiles[0].size.x < tiles[1].origin.x));
            let focus = cold.hit_test(area, center(layout.text)).unwrap();
            assert_eq!(focus, AIChatHit::FocusInput);
            assert_eq!(apply_chat_hit(&mut state, focus, 1), ChatClickStep::Dirty);

            let focused = AIChatPlaceholder::from_editor(&state);
            assert_eq!(dock(&state, viewport), area);
            assert_eq!(focused.input_text_rect(area), layout.text);
            assert_eq!(paint(&focused, area).texts, initial_paint.texts);
            assert_eq!(paint(&focused, area).round_rects, initial_paint.round_rects);
            assert_eq!(state.editor_ui.slides_panel.tab, tab);

            state.chat.insert_input_text("Edit", 2);
            state.chat.set_draft_preedit("中文", 0, "中文".len(), 3);
            let preedit = AIChatPlaceholder::from_editor(&state);
            let caret = preedit.input_caret_rect(area);
            assert!(layout.text.contains(caret.origin));
            assert_eq!(dock(&state, viewport), area);
            assert_eq!(targets(&preedit, area), initial_footer);
            state.chat.commit_draft_preedit("中文", 4);
            state.chat.insert_input_text("\nSecond line", 5);
            let multiline = dock(&state, viewport);
            let panel = AIChatPlaceholder::from_editor(&state);
            assert!(panel.input_text_rect(multiline).size.y > layout.text.size.y);
            assert_eq!(targets(&panel, multiline), initial_footer);
            assert!(escape_chat_focus(&mut state, 6));
            assert_eq!(dock(&state, viewport), multiline);
            assert_eq!(state.chat.input.text(), "Edit中文\nSecond line");
            assert!(!state.chat.focused);
            assert_eq!(state.editor_ui.slides_panel.tab, tab);
            assert_eq!(state.editor_ui.sidebar_open, sidebar);
        }
    }
}

#[test]
fn floating_composer_stages_context_inside_text_and_keeps_real_send_stop() {
    let fixture = jian_ops_schema::load_str(include_str!(
        "../../../../../../docs/testing/r110-draft-context/fixture.op"
    ))
    .unwrap();
    let mut state = EditorState::from_document(fixture.value);
    state.editor_ui.sidebar_open = false;
    let viewport = (820.0, 900.0);
    state.set_single_selection(NodeId::new("r110-a"));
    state.chat.set_input_text("Keep this text");
    let bare = dock(&state, viewport);
    let panel = AIChatPlaceholder::from_editor(&state);
    let text = panel.input_text_rect(bare);
    let buttons = targets(&panel, bare);
    let action = center(buttons[3]);
    assert_eq!(
        panel.hit_test(bare, action),
        Some(AIChatHit::InactiveComposerControl)
    );

    state.sync_chat_draft_layers(0);
    state.chat.add_attachment(ChatAttachment {
        name: "reference.txt".into(),
        media_type: "text/plain".into(),
        data: vec![1],
    });
    let area = dock(&state, viewport);
    let panel = AIChatPlaceholder::from_editor(&state);
    assert_eq!(panel.input_text_rect(area), text);
    assert_eq!(targets(&panel, area), buttons);
    assert!(panel.pinned_context_chips(area).is_empty());
    let mut tree = accesskit::TreeUpdate {
        nodes: vec![],
        tree: None,
        tree_id: accesskit::TreeId::ROOT,
        focus: accesskit::NodeId(0),
    };
    panel.append_inline_layers_to_access_tree(&mut tree, area);
    assert_eq!(tree.nodes.len(), 2);
    assert_eq!(tree.nodes[1].1.label(), Some("reference.txt"));
    let layer = tree.nodes[0].1.bounds().unwrap();
    let point = Point2D::new(
        (layer.x1 - 2.0) as f32,
        ((layer.y0 + layer.y1) * 0.5) as f32,
    );
    assert!(text.contains(point));
    let offset = state.chat.draft_layer_atoms()[0].offset;
    let hit = panel.hit_test(area, point).unwrap();
    assert_eq!(hit, AIChatHit::SelectDraftLayer(offset, offset + 1));
    apply_chat_hit(&mut state, hit, 1);
    assert!(state.chat.backspace_input(2));
    assert_eq!(state.chat.input.text(), "Keep this text");
    assert_eq!(state.chat.draft_layer_atoms().len(), 1);
    assert_eq!(state.selection_count(), 1);

    seed_available_model(&mut state);
    let attached = dock(&state, viewport);
    let panel = AIChatPlaceholder::from_editor(&state);
    assert_eq!(panel.hit_test(attached, action), Some(AIChatHit::Send));
    state.chat.messages.push(ChatMessage::assistant_streaming());
    let busy = dock(&state, viewport);
    assert!(busy.size.y > attached.size.y);
    assert_eq!(
        busy.origin.y + busy.size.y,
        attached.origin.y + attached.size.y
    );
    let panel = AIChatPlaceholder::from_editor(&state);
    let row = footer::footer(&panel, busy).unwrap();
    assert_eq!(
        panel.hit_test(busy, center(row.followup.unwrap())),
        Some(AIChatHit::Send)
    );
    let stop = panel.hit_test(busy, center(row.action)).unwrap();
    assert_eq!(stop, AIChatHit::Stop);
    apply_chat_hit(&mut state, stop, 2);
    assert_eq!(state.chat.input.text(), "Keep this text");
    assert!(footer::footer(
        &AIChatPlaceholder::from_editor(&state),
        dock(&state, viewport)
    )
    .unwrap()
    .followup
    .is_none());
    assert!(state.chat.pending_stop_chat);
    assert!(state.chat.pending_send.is_none());
}

#[test]
fn floating_canvas_note_conversation_tracks_tabs_live_activity_and_history() {
    use super::super::super::editor_canvas_conversation;
    use op_editor_core::{ChatActivity, ChatActivityStatus};

    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    state.editor_ui.reduced_motion = true;
    state.editor_ui.sample_editor_chrome(0);
    state.chat.title = "Create two frames".into();
    state.chat.new_tab();
    state.chat.title = "Utility dashboard".into();
    let mut message = ChatMessage::assistant_streaming();
    let activity = "Inspect dashboard frame and variables.";
    message.activities.push(ChatActivity {
        id: "inspect".into(),
        title: activity.into(),
        detail: None,
        status: ChatActivityStatus::Running,
        content_offset: None,
    });
    state.chat.messages.push(message);

    let viewport = (1298., 1029.);
    let area = dock(&state, viewport);
    let panel = AIChatPlaceholder::from_editor(&state);
    assert!(paint(&panel, area)
        .texts
        .iter()
        .any(|(s, ..)| s == activity));
    let root = accesskit::NodeId(crate::accessibility_regions::AI_CHAT_WIDGET_ID);
    let mut tree = accesskit::TreeUpdate {
        nodes: vec![(root, accesskit::Node::new(accesskit::Role::Group))],
        tree: None,
        tree_id: accesskit::TreeId::ROOT,
        focus: root,
    };
    editor_canvas_conversation::extend(&mut tree, &panel, area);
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.role() == accesskit::Role::Status && n.label() == Some(activity)));
    let button = |label: &str| {
        let r = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .unwrap()
            .1
            .bounds()
            .unwrap();
        Point2D::new(((r.x0 + r.x1) / 2.) as f32, ((r.y0 + r.y1) / 2.) as f32)
    };
    let collapse = panel
        .hit_test(area, button("Toggle agent activity"))
        .unwrap();
    let tab = panel.hit_test(area, button("Create two frames")).unwrap();
    let history = panel.hit_test(area, button("Chat history")).unwrap();
    assert_eq!(collapse, AIChatHit::ToggleCanvasChatActivity);
    assert_eq!(tab, AIChatHit::SwitchTab(0));
    assert_eq!(history, AIChatHit::OpenCanvasChatHistory);
    apply_chat_hit(&mut state, collapse, 1);
    let compact = dock(&state, viewport);
    assert_eq!(area.size.y - compact.size.y, 42.);
    assert!(state.chat.tabs()[1].has_streaming_turn());
    apply_chat_hit(&mut state, tab, 2);
    assert_eq!(state.chat.active_index(), 0);
    assert_eq!(state.chat.title, "Create two frames");
    assert!(state.chat.tabs()[1].has_streaming_turn());
    apply_chat_hit(&mut state, history, 3);
    assert!(state.editor_ui.pinned_chat_header.menu_open);
}

#[test]
fn floating_agent_activity_renders_provider_steps_as_localized_text() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    state.editor_ui.sample_editor_chrome(0);
    let mut message = ChatMessage::assistant_streaming();
    message.content =
        r#"<step title="Checking guidelines">Analyzing modification request...</step>"#.into();
    state.chat.messages.push(message);
    let area = dock(&state, (1298., 1029.));
    let panel = AIChatPlaceholder::from_editor(&state);
    let render = paint(&panel, area);
    let title = op_i18n::translate(Locale::EnUs, "ai.work.prepare");
    assert!(render.texts.iter().any(|(s, ..)| s == title));
    assert!(render.texts.iter().all(|(s, ..)| !s.contains("<step")));
}

#[test]
fn canvas_inspection_activity_names_the_real_frame_only_on_its_conversation() {
    let raw = r##"{"version":"1.2","variables":{"surface":{"type":"color","value":"#ffffff"}},"children":[{"type":"frame","id":"f","name":"Dashboard"}]}"##;
    let mut state = EditorState::from_document(jian_ops_schema::load_str(raw).unwrap().value);
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    state.chat.set_input_text("Edit dashboard.");
    assert!(state.chat.begin_send());
    let message = state.chat.messages.last_mut().unwrap();
    message.agent_name = Some("Echo".into());
    message.agent_color = Some("#70ccff".into());
    assert!(state.inspect_canvas_frame("f", "Echo".into(), "#70ccff".into(), 100));
    let panel = AIChatPlaceholder::from_editor_at(&state, 150);
    assert_eq!(
        panel.inspected_frame_label.as_deref(),
        Some("Inspect Dashboard frame and variables.")
    );
    state.chat.new_tab();
    assert!(AIChatPlaceholder::from_editor_at(&state, 180)
        .inspected_frame_label
        .is_none());
}
