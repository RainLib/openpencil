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
    let trigger = AIChatPlaceholder::from_editor(state)
        .composer_model_trigger(dock)
        .unwrap();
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
        key(
            state,
            dock,
            820.0,
            pressed,
            None,
            (false, false, false),
            false,
            20
        ),
        Some(true)
    );
}

#[test]
fn reasoning_arrow_selects_the_model_and_effort_without_sending_or_changing_the_draft() {
    use op_editor_core::agent_settings_connection::ProviderConnectOutcome;
    use op_editor_core::chat::{AgentProvider, EffortLevel, ModelEntry, ThinkingMode};
    use op_editor_core::PenNodeExt;

    let mut state = editor();
    state.editor_ui.external_cli_available = true;
    for provider in [AgentProvider::ClaudeCode, AgentProvider::CodexCli] {
        state
            .editor_ui
            .agent_settings
            .apply_provider_connect_outcome(
                provider,
                ProviderConnectOutcome {
                    connected: true,
                    ..Default::default()
                },
            );
    }
    state.chat.discovered_models = vec![
        ModelEntry::new(AgentProvider::ClaudeCode, "local-claude", "Claude fixture"),
        ModelEntry::new(AgentProvider::CodexCli, "local-codex", "Codex fixture"),
    ];
    state.rebuild_chat_models();
    state.chat.set_input_text("Refine the selected frame");
    let target = DesignId::new(state.active_children()[0].id_str());
    state.set_single_selection(target.clone());
    state.sync_chat_draft_layers(8);
    let dock = canvas_composer_rect(&state, 1100.0, 900.0).unwrap();
    open(&mut state, dock);
    assert!(text(&mut state, "Codex", 11));
    let tree = chooser_tree(&state, dock, 1100.0);
    let control = tree
        .nodes
        .iter()
        .find_map(|(_, n)| {
            (n.label() == Some("Reasoning effort · Codex fixture")).then(|| n.bounds().unwrap())
        })
        .unwrap();
    let at = Point2D::new(
        ((control.x0 + control.x1) / 2.0) as f32,
        ((control.y0 + control.y1) / 2.0) as f32,
    );
    let hit = AIChatPlaceholder::from_editor(&state)
        .hit_test(dock, at)
        .unwrap();
    assert_eq!(hit, AIChatHit::ShowModelReasoning(1));
    apply_chat_hit(&mut state, hit, 11);
    assert!(child_open(&state));
    assert_eq!(
        state.chat.selected_model, 0,
        "opening the submenu is not committing a choice"
    );
    let tree = chooser_tree(&state, dock, 1100.0);
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.role() == Role::MenuItem && n.label() == Some("High")));
    assert!(!tree
        .nodes
        .iter()
        .any(|(_, n)| n.role() == Role::MenuItem && n.label() == Some("Max")));
    press(&mut state, dock, "ArrowDown");
    press(&mut state, dock, "ArrowDown");
    press(&mut state, dock, "Enter");
    assert!(!state.editor_ui.chat_model_picker.open);
    assert_eq!(
        state.chat.selected_model_entry().unwrap().value,
        "local-codex"
    );
    assert_eq!(state.chat.effort_level, EffortLevel::High);
    assert_eq!(state.chat.thinking_mode, ThinkingMode::Enabled);
    assert_eq!(state.chat.input.text(), "Refine the selected frame");
    assert!(state.chat.pending_send.is_none());
    assert!(state.chat.begin_send());
    assert_eq!(
        state.chat.take_pending_turn().unwrap().layer_targets,
        Some(vec![target])
    );
}

#[test]
fn configured_svg_hover_keeps_ime_and_one_explicit_click_captures_the_draft() {
    for (w, h) in [(820.0, 900.0), (1298.0, 1029.0)] {
        let mut state = editor();
        state.svg_generation.quiver_available = true;
        state.chat.set_input_text("Vector fox 线条");
        state.chat.input.set_caret(3, 0);
        let dock = canvas_composer_rect(&state, w, h).unwrap();
        open(&mut state, dock);
        let card = AIChatPlaceholder::from_editor(&state)
            .model_picker_bounds(dock)
            .unwrap();
        let bands = Bands::new(card);
        let trigger = bands.svg.unwrap();
        assert!(hover(
            &mut state,
            dock,
            w,
            trigger.origin + trigger.size / 2.0
        ));
        assert!(search_focused(&state));
        assert!(text(&mut state, "search only", 12));
        let tree = chooser_tree(&state, dock, w);
        assert_eq!(tree.focus, NodeId(SEARCH));
        assert_eq!(tree_node(&tree, SVG).has_popup(), Some(HasPopup::Menu));
        assert!(!state.svg_generation.is_busy());

        let menu = svg::popup_bounds(&AIChatPlaceholder::from_editor(&state), bands, w).unwrap();
        let action = menu.origin + crate::Point2D::new(20.0, 45.0);
        assert_eq!(menu.size.x, 150.0);
        assert!(child_contains(&state, dock, w, action));
        assert!(press_child_or_dismiss(&mut state, dock, w, action, 13));
        assert!(!state.editor_ui.chat_model_picker.open);
        assert!(state.chat.pending_send.is_none());
        assert_eq!(state.chat.input.caret(), 3);
        assert_eq!(
            state.svg_generation.take_request().unwrap().prompt,
            "Vector fox 线条"
        );
        assert!(state.svg_generation.take_request().is_none());
    }
}

#[test]
fn svg_keyboard_escape_is_nested_and_empty_draft_never_queues() {
    let mut state = editor();
    state.svg_generation.quiver_available = true;
    let dock = canvas_composer_rect(&state, 820.0, 900.0).unwrap();
    open(&mut state, dock);
    for key in ["Tab", "Tab", "Enter"] {
        press(&mut state, dock, key);
    }
    assert_eq!(state.editor_ui.composer_model_focus, Some(Focus::SvgMenu));
    assert_eq!(
        chooser_tree(&state, dock, 820.0).focus,
        NodeId(svg::GENERATE)
    );
    press(&mut state, dock, "Escape");
    assert_eq!(state.editor_ui.composer_model_focus, Some(Focus::Svg));
    press(&mut state, dock, "Enter");
    press(&mut state, dock, "Enter");
    assert!(state.svg_generation.take_request().is_none());
    assert!(!owns_keyboard(&state));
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
            let trigger = AIChatPlaceholder::from_editor(&state)
                .composer_model_trigger(dock)
                .unwrap();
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
        820.0,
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

fn image_config(state: &mut EditorState, title: &str, usable: bool) -> String {
    let settings = &mut state.editor_ui.agent_settings;
    let id = settings.add_image_gen_profile();
    let p = settings.image_gen_profiles.last_mut().unwrap();
    p.name = title.into();
    if usable {
        p.api_key = "fixture-not-used".into();
    }
    id
}

fn chooser_tree(state: &EditorState, dock: Rect, width: f32) -> TreeUpdate {
    let root = NodeId(1);
    let mut tree = TreeUpdate {
        nodes: vec![(root, Node::new(Role::Window))],
        tree: Some(accesskit::Tree::new(root)),
        tree_id: accesskit::TreeId::ROOT,
        focus: root,
    };
    extend(
        &mut tree,
        &AIChatPlaceholder::from_editor(state),
        state,
        dock,
        width,
    );
    tree
}

fn tree_node(tree: &TreeUpdate, id: u64) -> &Node {
    &tree.nodes.iter().find(|(node, _)| node.0 == id).unwrap().1
}

#[test]
fn full_catalog_keeps_a_named_trigger_and_tall_scrollable_model_list() {
    let mut state = editor();
    let models = (0..26)
        .map(|i| format!("Fixture Model {i:02}"))
        .collect::<Vec<_>>();
    state.editor_ui.agent_settings.add_builtin_agent_configs(
        "Fixture provider",
        "fixture-not-a-secret",
        models.clone(),
        BuiltinAgentKind::OpenAiCompat,
        "http://127.0.0.1:9/v1",
    );
    state.rebuild_chat_models();
    state.chat.set_input_text("Keep the draft");
    let dock = canvas_composer_rect(&state, 1100.0, 900.0).unwrap();
    let panel = AIChatPlaceholder::from_editor(&state);
    assert_eq!(panel.composer_model_label(), models[0]);
    let trigger = panel.composer_model_trigger(dock).unwrap();
    assert!(
        trigger.size.x > 75.0,
        "the name must be clickable, not just the chevron"
    );
    let on_name = trigger.origin + Point2D::new(8.0, trigger.size.y * 0.5);
    assert_eq!(
        panel.hit_test(dock, on_name),
        Some(AIChatHit::ToggleModelPicker)
    );
    open(&mut state, dock);
    let panel = AIChatPlaceholder::from_editor(&state);
    let card = panel.model_picker_bounds(dock).unwrap();
    assert_eq!(card.size, Point2D::new(240.0, 552.0));
    let bands = Bands::new(card);
    assert_eq!(bands.picker.list.size.y, 418.0);
    let tree = chooser_tree(&state, dock, 1100.0);
    assert!(tree_node(&tree, LIST).children().len() >= 13);
    assert!(text(&mut state, "Fixture Model 25", 11));
    press(&mut state, dock, "ArrowDown");
    press(&mut state, dock, "Enter");
    assert_eq!(
        AIChatPlaceholder::from_editor(&state).composer_model_label(),
        models[25]
    );
    assert_eq!(state.chat.input.text(), "Keep the draft");
    assert!(state.chat.pending_send.is_none());
    let dock = canvas_composer_rect(&state, 360.0, 470.0).unwrap();
    open(&mut state, dock);
    let card = AIChatPlaceholder::from_editor(&state)
        .model_picker_bounds(dock)
        .unwrap();
    assert!(card.origin.y >= TOP_BAR_HEIGHT && card.size.y < 552.0);
}

#[test]
fn floating_groups_keep_the_measured_bands_and_image_child_flips_without_a_fake_svg_menu() {
    for (width, height) in [(820.0, 900.0), (1298.0, 1029.0)] {
        let mut state = editor();
        let dock = canvas_composer_rect(&state, width, height).unwrap();
        open(&mut state, dock);
        let panel = AIChatPlaceholder::from_editor(&state);
        let card = panel.model_picker_bounds(dock).unwrap();
        let bands = Bands::new(card);
        assert_eq!(card.size, Point2D::new(240.0, 170.0));
        assert_eq!(bands.picker.list.size.y, 36.0);
        assert_eq!(bands.image.unwrap().size.y, 33.0);
        assert_eq!(bands.picker.footer.size.y, 33.0);
        let tree = chooser_tree(&state, dock, width);
        let svg = tree_node(&tree, SVG);
        assert!(svg.is_disabled());
        assert!(svg.controls().is_empty());
        let r = svg.bounds().unwrap();
        let svg_center = Point2D::new(((r.x0 + r.x1) * 0.5) as f32, ((r.y0 + r.y1) * 0.5) as f32);
        assert_eq!(
            panel.hit_test(dock, svg_center),
            Some(AIChatHit::InactiveModelPickerRow)
        );
        assert_eq!(
            apply_chat_hit(&mut state, AIChatHit::InactiveModelPickerRow, 11),
            super::super::super::chat_click_flow::ChatClickStep::Clean
        );
        assert!(search_focused(&state));

        let image = bands.image.unwrap();
        let at = image.origin + image.size * 0.5;
        assert!(hover(&mut state, dock, width, at));
        assert!(search_focused(&state));
        assert_eq!(chooser_tree(&state, dock, width).focus, NodeId(SEARCH));
        apply_chat_hit(&mut state, AIChatHit::ToggleImageModelMenu, 12);
        assert!(!child_open(&state));
        assert!(search_focused(&state));
        assert!(hover(&mut state, dock, width, at));
        assert!(hover(&mut state, dock, width, Point2D::new(20.0, 200.0)));
        assert!(search_focused(&state));
        assert!(!child_open(&state));
        let panel = AIChatPlaceholder::from_editor(&state);
        let hit = panel.hit_test(dock, at).unwrap();
        assert_eq!(hit, AIChatHit::ToggleImageModelMenu);
        apply_chat_hit(&mut state, hit, 12);
        let panel = AIChatPlaceholder::from_editor(&state);
        let child = groups::popup_bounds(&panel, bands, width).unwrap();
        let right = child.origin.x > card.origin.x;
        assert_eq!(right, width > 900.0);
        assert_eq!(child.size.x, 166.0);
        let witness = child.origin + Point2D::new(20.0, 19.0);
        assert!(child_contains(&state, dock, width, witness));
        assert!(press_child_or_dismiss(&mut state, dock, width, witness, 13));
        // The information row absorbs the press. Only the explicit Settings
        // item changes the active surface.
        assert!(child_open(&state));
        assert!(!state.editor_ui.agent_settings_open);
        let tree = chooser_tree(&state, dock, width);
        assert_eq!(tree_node(&tree, IMAGE).has_popup(), Some(HasPopup::Menu));
        assert_eq!(
            tree_node(&tree, IMAGE_EMPTY).label(),
            Some("No image models configured")
        );
        assert_eq!(tree.focus, NodeId(IMAGE_CHOICE));
        assert!(press_child_or_dismiss(
            &mut state,
            dock,
            width,
            Point2D::new(20.0, 200.0),
            14
        ));
        assert!(!owns_keyboard(&state));
    }
}

#[test]
fn image_choice_and_settings_are_local_and_leave_text_model_draft_and_selection_alone() {
    let mut state = editor();
    state.set_single_selection(DesignId::new("r82-box"));
    state.chat.set_input_text("Leave my draft here");
    state.chat.input.set_caret(8, 0);
    state.editor_ui.agent_settings.add_builtin_agent_configs(
        "Saved chat",
        "fixture-only",
        ["piano"],
        BuiltinAgentKind::OpenAiCompat,
        "http://127.0.0.1:9/v1",
    );
    let a = image_config(&mut state, "Image A", true);
    let unused = image_config(&mut state, "Never configured", false);
    let b = image_config(&mut state, "Image B", true);
    let dock = canvas_composer_rect(&state, 820.0, 900.0).unwrap();
    open(&mut state, dock);
    assert!(text(&mut state, "not a chat model", 11));
    press(&mut state, dock, "Tab");
    assert_eq!(state.editor_ui.composer_model_focus, Some(Focus::Image));
    press(&mut state, dock, " ");
    let tree = chooser_tree(&state, dock, 820.0);
    assert_eq!(tree_node(&tree, IMAGE_CHOICE).label(), Some("Image A"));
    assert_eq!(tree_node(&tree, IMAGE_CHOICE + 1).label(), Some("Image B"));
    assert_eq!(
        tree_node(&tree, IMAGE_CHOICE).toggled(),
        Some(accesskit::Toggled::True)
    );
    press(&mut state, dock, "Escape");
    assert_eq!(state.editor_ui.composer_model_focus, Some(Focus::Image));
    assert!(owns_keyboard(&state));
    assert_eq!(
        state.editor_ui.chat_model_picker_input.text(),
        "not a chat model"
    );
    press(&mut state, dock, " ");
    press(&mut state, dock, "ArrowDown");
    press(&mut state, dock, "Enter");
    assert_eq!(
        state
            .editor_ui
            .agent_settings
            .active_image_gen_profile_id
            .as_deref(),
        Some(b.as_str())
    );
    assert_eq!(
        state.chat.selected_model_entry().unwrap().display_name,
        "piano"
    );
    assert_eq!(state.chat.input.text(), "Leave my draft here");
    assert_eq!(state.chat.input.caret(), 8);
    assert_eq!(state.selection.anchor, DesignId::new("r82-box"));
    assert!(state.chat.focused);
    assert!(state.chat.pending_send.is_none());
    assert!(!state.editor_ui.agent_settings.image_gen_enabled);

    state.editor_ui.agent_settings.remove_image_gen_profile(&a);
    state.editor_ui.agent_settings.remove_image_gen_profile(&b);
    assert_eq!(
        state.editor_ui.agent_settings.image_gen_profiles[0].id,
        unused
    );
    open(&mut state, dock);
    press(&mut state, dock, "Tab");
    press(&mut state, dock, "Enter");
    press(&mut state, dock, "Enter");
    assert!(state.editor_ui.agent_settings_open);
    assert_eq!(
        state.editor_ui.agent_settings.tab,
        op_editor_core::AgentSettingsTab::Images
    );
    assert_eq!(state.chat.input.caret(), 8);
    assert_eq!(state.chat.input.text(), "Leave my draft here");
    assert!(state.chat.pending_send.is_none());
    assert!(state
        .editor_ui
        .agent_settings
        .pending_image_gen_test
        .is_none());
}

#[test]
fn overflowed_image_choices_keep_the_keyboard_and_pointer_on_the_same_visible_rows() {
    let mut state = editor();
    let last = (0..32)
        .map(|index| image_config(&mut state, &format!("Image {index}"), true))
        .last()
        .unwrap();
    let viewport = (820.0, 600.0);
    let dock = canvas_composer_rect(&state, viewport.0, viewport.1).unwrap();
    open(&mut state, dock);
    press(&mut state, dock, "Tab");
    press(&mut state, dock, "Enter");
    let tree = chooser_tree(&state, dock, viewport.0);
    assert!(!tree.nodes.iter().any(|(id, _)| id.0 == IMAGE_CHOICE + 31));
    let menu = tree_node(&tree, IMAGE_MENU).bounds().unwrap();
    let center = Point2D::new(
        ((menu.x0 + menu.x1) * 0.5) as f32,
        ((menu.y0 + menu.y1) * 0.5) as f32,
    );
    assert_eq!(
        scroll(&mut state, dock, viewport.0, center, -28.0),
        Some(true)
    );
    press(&mut state, dock, "End");
    let tree = chooser_tree(&state, dock, viewport.0);
    assert_eq!(tree.focus, NodeId(IMAGE_CHOICE + 31));
    let end = tree_node(&tree, IMAGE_CHOICE + 31).bounds().unwrap();
    let row_center = Point2D::new(
        ((end.x0 + end.x1) * 0.5) as f32,
        ((end.y0 + end.y1) * 0.5) as f32,
    );
    assert!(press_child_or_dismiss(
        &mut state, dock, viewport.0, row_center, 24
    ));
    assert_eq!(
        state
            .editor_ui
            .agent_settings
            .active_image_gen_profile_id
            .as_deref(),
        Some(last.as_str())
    );
    assert!(!owns_keyboard(&state));
}
