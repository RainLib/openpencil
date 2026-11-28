use super::*;
use crate::widgets::editor_workspace::canvas_composer_rect;
use op_editor_core::{BuiltinAgentKind, NodeId as DesignId};

const FIXTURE: &str = include_str!("../../../../docs/testing/r82-scale-tool/fixture.op");

fn editor() -> EditorState {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state
}

fn open(state: &mut EditorState, dock: Rect) {
    let trigger = model_trigger(dock);
    let at = trigger.origin + trigger.size * 0.5;
    let hit = AIChatPlaceholder::from_editor(state)
        .hit_test(dock, at)
        .unwrap();
    assert_eq!(hit, AIChatHit::ToggleModelPicker);
    apply_chat_hit(state, hit, 10);
    assert!(search_focused(state));
    assert!(!state.editor_ui.sidebar_open);
}

fn press(state: &mut EditorState, dock: Rect, pressed: &str) {
    assert_eq!(
        key(state, dock, pressed, None, (false, false, false), false, 20),
        Some(true)
    );
}

#[test]
fn composer_model_picker_keeps_r94_bounds_in_blank_selected_and_multiline_draft() {
    for (w, h) in [(820.0, 900.0), (1298.0, 1029.0)] {
        let mut state = editor();
        for step in 0..3 {
            if step == 1 {
                state.set_single_selection(DesignId::new("r82-box"));
            } else if step == 2 {
                state
                    .chat
                    .set_input_text("First line\nSecond line\nThird line");
                state.chat.input.set_caret(5, 0);
            }
            let dock = canvas_composer_rect(&state, w, h).unwrap();
            let draft = state.chat.input.text().to_string();
            let caret = state.chat.input.caret();
            open(&mut state, dock);
            assert_eq!(canvas_composer_rect(&state, w, h), Some(dock));
            let trigger = model_trigger(dock);
            let popup = AIChatPlaceholder::from_editor(&state)
                .model_picker_bounds(dock)
                .unwrap();
            assert_eq!(popup.size.x, 240.0);
            assert_eq!(
                popup.origin.x + popup.size.x,
                trigger.origin.x + trigger.size.x
            );
            assert_eq!(popup.origin.y + popup.size.y, trigger.origin.y - 4.0);
            assert!(state.chat.available_models.is_empty());
            assert!(text(&mut state, "not a model\n", 11));
            press(&mut state, dock, "Enter");
            assert!(owns_keyboard(&state));
            assert_eq!(
                state.editor_ui.chat_model_picker_input.text(),
                "not a model"
            );
            assert!(!state.chat.has_streaming_turn());
            assert!(state.chat.pending_send.is_none());
            press(&mut state, dock, "Escape");
            assert!(state.chat.focused);
            assert_eq!(state.chat.input.text(), draft);
            assert_eq!(state.chat.input.caret(), caret);
            assert_eq!(canvas_composer_rect(&state, w, h), Some(dock));
            assert!(state.editor_ui.chat_model_picker_input.text().is_empty());
        }
    }
}

#[test]
fn composer_model_picker_routes_filtered_keyboard_selection_to_saved_provider() {
    let mut state = editor();
    state.editor_ui.agent_settings.add_builtin_agent_configs(
        "Local test provider",
        "fixture-only",
        ["local-piano", "local-cello"],
        BuiltinAgentKind::OpenAiCompat,
        "http://127.0.0.1:9/v1",
    );
    state.chat.set_input_text("Never submit this draft");
    state.chat.input.set_caret(4, 0);
    let dock = canvas_composer_rect(&state, 820.0, 900.0).unwrap();
    open(&mut state, dock);
    press(&mut state, dock, "Enter"); // An unhighlighted query is never a send.
    assert!(owns_keyboard(&state));
    assert!(text(&mut state, "cello", 11));
    press(&mut state, dock, "ArrowDown");

    let root = NodeId(1);
    let run = super::super::super::ai_chat_run_settings::accessibility::TRIGGER_ID;
    let mut parent = Node::new(Role::Window);
    parent.set_children(vec![NodeId(run)]);
    let mut tree = TreeUpdate {
        nodes: vec![(root, parent)],
        tree: Some(accesskit::Tree::new(root)),
        tree_id: accesskit::TreeId::ROOT,
        focus: root,
    };
    extend(
        &mut tree,
        &AIChatPlaceholder::from_editor(&state),
        &state,
        dock,
    );
    let get = |id| &tree.nodes.iter().find(|(node, _)| node.0 == id).unwrap().1;
    assert_eq!(
        get(root.0).children(),
        &[NodeId(run), NodeId(TRIGGER), NodeId(DIALOG)]
    );
    assert_eq!(get(TRIGGER).label(), Some("Choose model"));
    assert_eq!(get(TRIGGER).has_popup(), Some(HasPopup::Dialog));
    assert_eq!(tree.focus, NodeId(SEARCH));
    assert_eq!(get(SEARCH).value(), Some("cello"));
    let option = get(SEARCH).active_descendant().unwrap();
    assert_eq!(get(option.0).label(), Some("local-cello"));

    press(&mut state, dock, "Enter");
    assert!(!owns_keyboard(&state));
    assert!(state.chat.focused);
    assert_eq!(
        state.chat.selected_model_entry().unwrap().display_name,
        "local-cello"
    );
    assert_eq!(state.chat.input.text(), "Never submit this draft");
    assert_eq!(state.chat.input.caret(), 4);
    assert_eq!(canvas_composer_rect(&state, 820.0, 900.0), Some(dock));
    assert!(state.chat.pending_send.is_none());
    assert!(state.chat.messages.is_empty());
    assert!(state
        .editor_ui
        .agent_settings
        .pending_builtin_model_catalog_refreshes
        .is_empty());
}
