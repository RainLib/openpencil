use super::*;
use crate::widgets::editor_workspace::canvas_composer_rect;

const FIXTURE: &str = include_str!("../../../../docs/testing/r82-scale-tool/fixture.op");

fn editor() -> EditorState {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.locale = Locale::EnUs;
    state
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

fn context_trigger(state: &EditorState, dock: Rect) -> Rect {
    AIChatPlaceholder::from_editor(state)
        .composer_context_trigger(dock)
        .unwrap()
}

fn popup(dock: Rect, plus: Rect) -> Rect {
    popup_at(dock, plus, ITEMS.len())
}

fn keyboard(state: &mut EditorState, pressed: &str) {
    assert_eq!(key(state, pressed, (false, false, false), 20), Some(true));
}

#[test]
fn composer_context_menu_keeps_the_same_anchor_with_draft_and_context() {
    for (w, h, blank_x, selected_x) in [(820.0, 900.0, 97.5, 27.0), (1298.0, 1029.0, 336.5, 222.0)]
    {
        let mut state = editor();
        for (step, x) in [blank_x, selected_x, selected_x].into_iter().enumerate() {
            if step == 1 {
                state.set_single_selection(op_editor_core::NodeId::new("r82-box"));
            } else if step == 2 {
                state.chat.set_input_text("First draft line\nAnother one");
                state.chat.input.set_caret(18, 0);
            }
            let dock = canvas_composer_rect(&state, w, h).unwrap();
            let height = [44.0, 72.0, 123.5][step];
            assert_eq!(dock.size.y, height);
            let y = h - 12.0 - 34.0;
            let plus = context_trigger(&state, dock);
            assert_eq!(plus, Rect::xywh(x, y, 24.0, 24.0));
            let menu = popup(dock, plus);
            assert_eq!(menu, Rect::xywh(x, y - 237.0, 210.0, 233.0));
            assert_eq!(row(menu, 0), Rect::xywh(x + 5.0, y - 205.0, 200.0, 28.0));
            let panel = AIChatPlaceholder::from_editor(&state);
            assert_eq!(
                panel.hit_test(dock, center(plus)),
                Some(AIChatHit::ToggleComposerContext)
            );

            let draft = state.chat.input.text().to_owned();
            let caret = state.chat.input.caret();
            assert!(press(&mut state, dock, center(plus), 10));
            assert_eq!(state.editor_ui.composer_context_focus, Focus::Menu(None));
            assert!(!state.chat.focused);
            assert!(!state.chat.pending_attachment_pick);
            keyboard(&mut state, "x");
            keyboard(&mut state, "Escape");
            assert!(state.chat.focused);
            assert_eq!(state.chat.input.text(), draft);
            assert_eq!(state.chat.input.caret(), caret);
            assert_eq!(canvas_composer_rect(&state, w, h), Some(dock));
            assert_eq!(state.selection_count(), usize::from(step != 0));
            assert!(state.chat.pending_send.is_none());
        }
    }
}

#[test]
fn composer_context_menu_keys_and_actions_keep_unavailable_routes_honest() {
    let mut state = editor();
    state.set_single_selection(op_editor_core::NodeId::new("r82-box"));
    state.chat.set_input_text("Never send this test draft");
    state.chat.input.set_caret(7, 0);
    let dock = canvas_composer_rect(&state, 820.0, 900.0).unwrap();
    let plus = context_trigger(&state, dock);
    let menu = popup(dock, plus);
    for index in [1, 3] {
        assert!(press(&mut state, dock, center(plus), 10));
        assert_eq!(
            hover(&mut state, dock, center(row(menu, index))),
            Some(false)
        );
        assert!(press(&mut state, dock, center(row(menu, index)), 11));
        assert!(open(&state));
        assert!(!state.chat.pending_attachment_pick);
        assert!(!state.editor_ui.scene_template_center.open);
        keyboard(&mut state, "Escape");
    }
    state.editor_ui.composer_context_focus = Focus::Trigger;
    keyboard(&mut state, " ");
    assert_eq!(state.editor_ui.composer_context_focus, Focus::Menu(Some(0)));
    keyboard(&mut state, "ArrowDown");
    assert_eq!(state.editor_ui.composer_context_focus, Focus::Menu(Some(2)));
    keyboard(&mut state, "Enter");
    assert!(!open(&state));
    assert!(state.editor_ui.scene_template_center.open);
    assert_eq!(
        state.editor_ui.scene_template_center.tab,
        AssetCenterTab::Styles
    );
    assert_eq!(
        state.editor_ui.scene_template_center.chrome_focus,
        AssetCenterFocus::Tab(AssetCenterTab::Styles)
    );
    assert!(state.editor_ui.pinned_style_guide.is_none());
    assert!(!state.chat.pending_attachment_pick);
    state.editor_ui.close_scene_template_center();
    state.editor_ui.composer_context_focus = Focus::Trigger;
    keyboard(&mut state, " ");
    keyboard(&mut state, "Enter");
    assert!(state.chat.pending_attachment_pick);
    assert!(state.chat.focused);
    assert_eq!(state.chat.input.caret(), 7);
    assert_eq!(state.chat.input.text(), "Never send this test draft");
    assert_eq!(state.selection_count(), 1);
    assert!(state.chat.pending_send.is_none());
    assert!(state.chat.messages.is_empty());
}

#[test]
fn composer_context_menu_exposes_anchored_ax_order_and_disabled_choices() {
    let mut state = editor();
    let dock = canvas_composer_rect(&state, 820.0, 900.0).unwrap();
    toggle(&mut state, true, 10);
    let root = NodeId(1);
    let chat = NodeId(crate::accessibility_regions::AI_CHAT_WIDGET_ID);
    let mut parent = Node::new(Role::Window);
    parent.set_children(vec![chat]);
    let mut tree = TreeUpdate {
        nodes: vec![(root, parent)],
        tree: Some(accesskit::Tree::new(root)),
        tree_id: accesskit::TreeId::ROOT,
        focus: root,
    };
    let panel = AIChatPlaceholder::from_editor(&state);
    extend(&mut tree, &panel, dock);
    let node = |id| &tree.nodes.iter().find(|(n, _)| n.0 == id).unwrap().1;
    assert_eq!(
        node(root.0).children(),
        &[chat, NodeId(TRIGGER), NodeId(MENU)]
    );
    let trigger = node(TRIGGER);
    assert_eq!(trigger.label(), Some("Add to context"));
    assert_eq!(trigger.has_popup(), Some(HasPopup::Menu));
    assert_eq!(trigger.is_expanded(), Some(true));
    assert_eq!(trigger.controls(), &[NodeId(MENU)]);
    let menu = node(MENU);
    assert_eq!(menu.role(), Role::Menu);
    assert_eq!(menu.label(), Some("Add to context"));
    assert_eq!(tree.focus, NodeId(FIRST));
    assert_eq!(menu.children().len(), ITEMS.len());
    for (index, (&id, &item)) in menu.children().iter().zip(&ITEMS).enumerate() {
        assert_eq!(id.0, FIRST + index as u64);
        let row = node(id.0);
        assert_eq!(row.role(), Role::MenuItem);
        assert_eq!(row.label(), Some(item.label(&panel)));
        assert_eq!(row.is_disabled(), !item.enabled(&panel));
        assert_eq!(
            row.description(),
            row.is_disabled().then_some(unavailable(Locale::EnUs))
        );
    }
}
