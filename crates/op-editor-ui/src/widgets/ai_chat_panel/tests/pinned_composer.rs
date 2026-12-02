//! Shared professional dock geometry, including the detached footer surface.

use super::support::{seed_available_model, PanelPaintBackend};
use crate::accessibility_regions::{
    AI_CHAT_WIDGET_ID, PINNED_COMPOSER_ACTION_ID, RUN_SETTINGS_TRIGGER_ID,
};
use crate::widgets::{
    ai_chat_mention_picker as mentions,
    ai_chat_model_picker::composer as model,
    ai_chat_pinned_composer as pinned, ai_chat_run_settings as run,
    composer_context_menu as context,
    host_canvas_geometry::{self, PinnedChat},
    icons::Icon,
    AIChatHit, AIChatPlaceholder, PaintCx, Widget,
};
use crate::{Color, Rect};
use accesskit::{Node, NodeId, Role, TreeUpdate};
use op_editor_core::chat::composer_mentions::{BundledChatSkill, ChatSkillRef};
use op_editor_core::{chat::ChatAttachment, ChatMessage, EditorState, Locale};

fn tree(
    state: &EditorState,
    panel: &AIChatPlaceholder<'_>,
    dock: Rect,
    w: f32,
    h: f32,
) -> TreeUpdate {
    let root = NodeId(1);
    let mut parent = Node::new(Role::Window);
    parent.set_children([NodeId(AI_CHAT_WIDGET_ID)].to_vec());
    let mut tree = TreeUpdate {
        nodes: vec![
            (root, parent),
            (NodeId(AI_CHAT_WIDGET_ID), panel.access_node()),
        ],
        tree: Some(accesskit::Tree::new(root)),
        tree_id: accesskit::TreeId::ROOT,
        focus: root,
    };
    run::accessibility::extend(&mut tree, state, dock, (w, h), 0);
    model::extend(&mut tree, panel, state, dock, w);
    context::extend(&mut tree, panel, dock);
    mentions::extend(&mut tree, panel, dock, h);
    pinned::input::extend(&mut tree, panel, dock);
    tree
}

#[test]
fn pinned_footer_paint_hit_and_ax_share_one_row_at_desktop_and_820() {
    for (w, h, expanded) in [
        (1280.0, 1130.0, false),
        (820.0, 900.0, false),
        (1280.0, 1130.0, true),
    ] {
        let mut state = EditorState::new();
        state.editor_ui.home.hide();
        state.editor_ui.enter_chat_tab();
        state.editor_ui.comments.mode = true;
        state.editor_ui.pinned_chat_header.expanded = expanded;
        state.editor_ui.locale = Locale::EnUs;
        let Some(PinnedChat::At(dock)) = host_canvas_geometry::pinned_chat(&state, w, h) else {
            panic!("expected a settled Chat dock");
        };
        let row = pinned::footer(&AIChatPlaceholder::from_editor(&state), dock).unwrap();
        let expected = [row.add, row.run, row.model, row.action];
        if w == 1280.0 && !expanded {
            assert_eq!(dock.origin.x, 8.0);
            assert_eq!(dock.size.x, 378.0);
            assert_eq!(
                expected,
                [
                    Rect::xywh(15.0, 1089.5, 24.0, 24.0),
                    Rect::xywh(296.0, 1089.5, 27.0, 24.0),
                    Rect::xywh(329.0, 1093.5, 18.0, 16.0),
                    Rect::xywh(355.0, 1091.5, 20.0, 20.0),
                ]
            );
        }
        let mut top = 0.0;
        for mode in 0..4 {
            if mode == 1 {
                state.chat.set_input_text("Keep the spacing");
                // Unavailable with a draft: no click should clear or queue it.
            } else if mode == 2 {
                seed_available_model(&mut state);
                assert!(state.chat.add_attachment(ChatAttachment {
                    name: "ref.png".into(),
                    media_type: "image/png".into(),
                    data: vec![1],
                }));
            } else if mode == 3 {
                state.chat.messages.push(ChatMessage::assistant_streaming());
            }
            let panel = AIChatPlaceholder::from_editor(&state);
            let actual = pinned::footer(&panel, dock).unwrap();
            assert_eq!(
                [actual.add, actual.run, actual.model, actual.action],
                expected
            );
            let tree = tree(&state, &panel, dock, w, h);
            let mut painted = PanelPaintBackend::default();
            panel.paint(
                &mut PaintCx {
                    backend: &mut painted,
                },
                dock,
            );
            let chip_options = [
                (
                    row.add,
                    context::TRIGGER,
                    AIChatHit::ToggleComposerContext,
                    false,
                ),
                (
                    row.run,
                    RUN_SETTINGS_TRIGGER_ID,
                    if mode == 3 {
                        AIChatHit::InactiveComposerControl
                    } else {
                        AIChatHit::ToggleParallelAgentsPicker
                    },
                    mode == 3,
                ),
                (
                    row.model,
                    model::TRIGGER,
                    AIChatHit::ToggleModelPicker,
                    false,
                ),
                (
                    row.action,
                    PINNED_COMPOSER_ACTION_ID,
                    match mode {
                        2 => AIChatHit::Send,
                        3 => AIChatHit::Stop,
                        _ => AIChatHit::InactiveComposerControl,
                    },
                    mode < 2,
                ),
            ];
            for (rect, id, hit, disabled) in chip_options {
                let node = &tree.nodes.iter().find(|(n, _)| n.0 == id).unwrap().1;
                let r = node.bounds().unwrap();
                assert_eq!(
                    [r.x0, r.y0, r.x1, r.y1],
                    [
                        f64::from(rect.origin.x),
                        f64::from(rect.origin.y),
                        f64::from(rect.origin.x + rect.size.x),
                        f64::from(rect.origin.y + rect.size.y),
                    ]
                );
                assert_eq!(node.is_disabled(), disabled);
                assert_eq!(
                    panel.hit_test(dock, rect.origin + rect.size * 0.5),
                    Some(hit)
                );
            }
            assert!(painted
                .round_rects
                .iter()
                .any(|(rect, radius, _)| *rect == row.action && *radius == 10.0));
            for (rect, icon) in [
                (row.add, Icon::Plus),
                (row.run, Icon::Rocket),
                (row.model, Icon::ChevronDown),
            ] {
                assert!(painted.svg_paths.iter().zip(&painted.svg_strokes).any(
                    |(path, (point, _, _, _))| {
                        icon.paths().contains(&path.as_str()) && rect.contains(*point)
                    }
                ));
            }
            let card = painted
                .round_rects
                .iter()
                .find(|(_, _, fill)| *fill == Color::rgb_u8(39, 39, 42))
                .unwrap()
                .0;
            assert_eq!(card.origin.x, dock.origin.x);
            assert_eq!(card.origin.y + card.size.y, dock.origin.y + dock.size.y);
            if mode == 0 {
                top = card.origin.y;
                assert_eq!(card.size.y, 91.0);
                let copy = "Describe what you want to design or change…";
                assert_eq!(panel.label_input_placeholder, copy);
                let (_, size, _, origin) = painted
                    .texts
                    .iter()
                    .find(|(label, size, _, at)| {
                        *size == 13.0
                            && card.contains(*at)
                            && label.starts_with("Describe what")
                            && (label == copy || label.ends_with('…'))
                            && copy.starts_with(label.trim_end_matches('…'))
                    })
                    .expect("the localized prompt fits or elides inside the real card");
                assert_eq!((*size, origin.x), (13.0, dock.origin.x + 11.0));
            } else if mode == 2 {
                assert!(card.origin.y < top);
                let text = panel.input_text_rect(dock);
                let chip = panel.pinned_context_chips(dock)[0].0;
                assert!(chip.origin.y + chip.size.y < text.origin.y);
                let point = chip.origin + chip.size * 0.5;
                assert_eq!(
                    panel.hit_test(dock, point),
                    Some(AIChatHit::RemoveAttachment(0))
                );
            }
            assert!(state.chat.pending_send.is_none());
        }
    }
}

#[test]
fn pinned_sources_keep_a_clean_placeholder_and_announce_available_shortcuts() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.locale = Locale::EnUs;
    state.editor_ui.enter_chat_tab();
    state.editor_ui.chat_mention_sources.attach_file = true;
    let dock = Rect::xywh(8.0, 70.0, 122.0, 730.0);
    {
        let panel = AIChatPlaceholder::from_editor(&state);
        let [hint, ..] = pinned::empty_draft_hint(&panel).unwrap();
        assert!(hint.contains('@') && !hint.contains('/'));
    }
    state.editor_ui.chat_mention_sources.bundled_skills =
        Some(std::sync::Arc::new(vec![BundledChatSkill {
            name: "synthetic".into(),
            description: String::new(),
        }]));
    let panel = AIChatPlaceholder::from_editor(&state);
    let mut paint = PanelPaintBackend::default();
    crate::widgets::editor_composer_card::paint(
        &panel,
        &mut PaintCx {
            backend: &mut paint,
        },
        dock,
    );
    assert!(paint
        .texts
        .iter()
        .any(|(text, _, _, _)| text.starts_with("Describe") && !text.contains('@')));
    let accessible = panel.access_node();
    assert!(accessible
        .description()
        .is_some_and(|text| text.contains('@') && text.contains('/')));
    state.chat.set_input_text("Synthetic author text");
    let panel = AIChatPlaceholder::from_editor(&state);
    assert_eq!(panel.access_node().description(), None);
}

#[test]
fn pinned_context_shares_rows_and_keeps_multibyte_caret_and_footer_anchored() {
    let mut state = EditorState::new();
    state.editor_ui.home.hide();
    state.editor_ui.locale = Locale::EnUs;
    state.editor_ui.enter_chat_tab();
    state.editor_ui.comments.mode = true;
    state.chat.set_input_text("Synthetic 文");
    state.chat.focus_input_at_end(1);
    state.chat.set_draft_preedit("字", 0, "字".len(), 2);
    let dock = Rect::xywh(8.0, 70.0, 378.0, 730.0);
    let before = AIChatPlaceholder::from_editor(&state);
    let base_input = before.input_text_rect(dock);
    let base_caret = before.input_caret_rect(dock);
    let base_footer = pinned::footer(&before, dock).unwrap();
    assert!(state.chat.add_attachment(ChatAttachment {
        name: "brief.md".into(),
        media_type: "text/markdown".into(),
        data: b"# Synthetic".to_vec(),
    }));
    state.chat.draft_context.skill = Some(ChatSkillRef::Bundled("dashboard".into()));
    state
        .chat
        .draft_context
        .font_families
        .push("Archivo".into());
    let panel = AIChatPlaceholder::from_editor(&state);
    let chips = panel.pinned_context_chips(dock);
    assert_eq!(chips.len(), 3);
    assert!(chips
        .iter()
        .all(|(chip, _, _)| chip.origin.y == chips[0].0.origin.y
            && chip.origin.y + chip.size.y < base_input.origin.y));
    assert_eq!(panel.input_text_rect(dock), base_input);
    assert_eq!(panel.input_caret_rect(dock), base_caret);
    let footer = pinned::footer(&panel, dock).unwrap();
    assert_eq!(
        [footer.add, footer.run, footer.model, footer.action],
        [
            base_footer.add,
            base_footer.run,
            base_footer.model,
            base_footer.action
        ]
    );

    for i in 1..4 {
        assert!(state.chat.add_attachment(ChatAttachment {
            name: format!("中文-Synthetic-long-filename-{i}.md"),
            media_type: "text/plain".into(),
            data: vec![1],
        }));
    }
    state
        .chat
        .draft_context
        .font_families
        .extend(["Large fixture".into(), "Narrow fixture".into()]);
    let panel = AIChatPlaceholder::from_editor(&state);
    let dock = Rect::xywh(8.0, 70.0, 122.0, 730.0);
    let tree = tree(&state, &panel, dock, 820.0, 900.0);
    let chat_node = &tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == AI_CHAT_WIDGET_ID)
        .unwrap()
        .1;
    let chips = panel.pinned_context_chips(dock);
    assert_eq!(chips.len(), 8);
    assert_eq!(chat_node.children().len(), chips.len());
    assert!(panel.pre_draft_context_h(dock.size.x) <= 4.0 * 28.0);
    let input = panel.input_text_rect(dock);
    let mut paint = PanelPaintBackend::default();
    panel.paint(
        &mut PaintCx {
            backend: &mut paint,
        },
        dock,
    );
    for ((chip, hit, name), id) in chips.into_iter().zip(chat_node.children()) {
        assert!(
            chip.origin.x >= dock.origin.x
                && chip.origin.x + chip.size.x <= dock.origin.x + dock.size.x
        );
        assert!(chip.origin.y + chip.size.y < input.origin.y);
        assert_eq!(
            panel.hit_test(dock, chip.origin + chip.size * 0.5),
            Some(hit)
        );
        assert!(paint.round_rects.iter().any(|(rect, _, _)| *rect == chip));
        let node = &tree.nodes.iter().find(|(node, _)| node == id).unwrap().1;
        assert_eq!(node.label(), Some(format!("Remove {name}").as_str()));
        let r = node.bounds().unwrap();
        assert_eq!(
            [r.x0, r.y0, r.x1, r.y1],
            [
                chip.origin.x,
                chip.origin.y,
                chip.origin.x + chip.size.x,
                chip.origin.y + chip.size.y
            ]
            .map(f64::from)
        );
    }
}
