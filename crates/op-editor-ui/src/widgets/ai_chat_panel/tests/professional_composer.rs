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
fn floating_composer_stages_context_above_text_and_keeps_real_send_stop() {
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
    let chips = panel.pinned_context_chips(area);
    assert_eq!(chips.len(), 2);
    for (chip, _, _) in &chips {
        assert!(chip.origin.y + chip.size.y <= text.origin.y);
    }
    let (attachment, _, _) = &chips[0];
    assert_eq!(
        panel.hit_test(area, center(*attachment)),
        Some(AIChatHit::RemoveAttachment(0))
    );
    let (layer, _, _) = &chips[1];
    let offset = state.chat.draft_layer_atoms()[0].offset;
    assert_eq!(
        panel.hit_test(area, center(*layer)),
        Some(AIChatHit::SelectDraftLayer(offset, offset + 1))
    );
    let remove = Point2D::new(layer.origin.x + layer.size.x - 9.0, center(*layer).y);
    let hit = panel.hit_test(area, remove).unwrap();
    assert_eq!(hit, AIChatHit::RemoveDraftLayer(offset));
    let caret = state.chat.input.caret();
    apply_chat_hit(&mut state, hit, 1);
    assert_eq!(state.chat.input.text(), "Keep this text");
    assert_eq!(state.chat.input.caret(), caret);
    assert!(state.chat.draft_layer_atoms().is_empty());
    assert_eq!(state.selection_count(), 1);

    seed_available_model(&mut state);
    let attached = dock(&state, viewport);
    let panel = AIChatPlaceholder::from_editor(&state);
    assert_eq!(panel.hit_test(attached, action), Some(AIChatHit::Send));
    state.chat.messages.push(ChatMessage::assistant_streaming());
    let busy = dock(&state, viewport);
    assert_eq!(busy, attached);
    assert_eq!(
        targets(&AIChatPlaceholder::from_editor(&state), busy),
        buttons
    );
    let stop = AIChatPlaceholder::from_editor(&state)
        .hit_test(busy, action)
        .unwrap();
    assert_eq!(stop, AIChatHit::Stop);
    apply_chat_hit(&mut state, stop, 2);
    assert_eq!(state.chat.input.text(), "Keep this text");
    assert_eq!(dock(&state, viewport), attached);
    assert!(state.chat.pending_stop_chat);
    assert!(state.chat.pending_send.is_none());
}
