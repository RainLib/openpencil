use super::WidgetHostNative;
use op_editor_core::{AgentProvider, EditorState, ModelEntry, NodeId, PinnedChatControl, Tool};
use op_editor_ui::widgets::host_canvas_geometry::{canvas_rect, toolbar_rect_for};
use op_editor_ui::widgets::{AIChatHit, AIChatPlaceholder, Toolbar, ToolbarAction, ToolbarHit};
use op_editor_ui::Point2D;

const W: f32 = 1280.0;
const H: f32 = 1130.0;

fn open() -> WidgetHostNative {
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.2","children":[
          {"type":"frame","id":"sheet","name":"Field log","width":200,"height":100,
           "reusable":true,"children":[]}
        ]}"#,
    )
    .unwrap()
    .value;
    let mut host = WidgetHostNative::new();
    let mut library = EditorState::from_document(doc).into_bundled_library();
    let ui = &mut library.editor_ui;
    ui.home.hide();
    ui.reduced_motion = true;
    ui.enter_chat_tab();
    assert!(host.exchange_document_tab_state(Box::new(library)).is_ok());
    host.last_viewport_w = W;
    host.last_viewport_h = H;
    host
}

#[test]
fn bundled_rail_navigates_and_direct_edit_paths_refuse_writes() {
    let mut host = open();
    let before = host.editor_state().doc.clone();
    let rev = host.editor_state().document_revision();
    let rect = toolbar_rect_for(host.editor_state(), W, H);
    assert_eq!(rect.size.y, 176.0);
    let x = rect.origin.x + 18.0;
    let y = rect.origin.y;
    let rail = Toolbar::for_editor(host.editor_state());
    for (offset, hit) in [
        (18.0, ToolbarHit::Tool(Tool::Select)),
        (50.0, ToolbarHit::Tool(Tool::Hand)),
        (
            82.0,
            ToolbarHit::Action(ToolbarAction::ToggleVariablesPanel),
        ),
        (114.0, ToolbarHit::Action(ToolbarAction::FindLayers)),
        (158.0, ToolbarHit::Action(ToolbarAction::CommandPalette)),
    ] {
        assert_eq!(rail.hit_test(rect, Point2D::new(x, y + offset)), Some(hit));
    }
    assert!(!host.apply_toggle_comment_mode());
    assert!(!host.editor_state().editor_ui.comments.mode);
    host.apply_set_tool(Tool::Frame);
    assert_eq!(host.editor_state().tool, Tool::Select);
    assert!(host.apply_press(x, y + 114.0, W, H));
    assert_eq!(
        host.editor_state().editor_ui.editor_navigation.view,
        Some(op_editor_core::toolbar_state::EditorNavigationView::Layers)
    );
    assert!(host.apply_escape());
    assert!(host.apply_press(x, y + 82.0, W, H));
    assert!(host.editor_state().editor_ui.variables_panel_open);
    host.apply_toggle_variables_panel();

    host.apply_set_tool(Tool::Hand);
    let canvas = canvas_rect(host.editor_state(), W, H);
    let p = canvas.origin + canvas.size * 0.5;
    let pan_x = host.editor_state().viewport.pan_x;
    host.apply_press(p.x, p.y, W, H);
    host.apply_cursor_move(p.x + 24.0, p.y);
    host.apply_release_with_viewport(W, H);
    assert_ne!(host.editor_state().viewport.pan_x, pan_x);

    host.apply_set_tool(Tool::Select);
    host.editor_state_mut()
        .set_single_selection(NodeId::new("sheet"));
    assert!(host.apply_copy());
    host.apply_paste();
    host.apply_cut();
    host.apply_delete();
    host.apply_duplicate();
    host.apply_nudge(16.0, 0.0);
    host.editor_state_mut()
        .editor_ui
        .component_browser_pending_insert =
        Some(("openpencil-starter".into(), "btn-primary".into()));
    assert!(host.drain_component_browser_insert(W, H));
    host.insert_left_component_ref(
        &op_editor_core::editor_ui_state::left_assets::ComponentOrigin::Document(NodeId::new(
            "sheet",
        )),
        Point2D::new(400.0, 250.0),
    );
    assert!(!host
        .editor_state_mut()
        .apply(op_editor_core::EditorCommand::InstantiateComponent {
            component_id: NodeId::new("sheet"),
        }));
    assert_eq!(host.editor_state().doc, before);
    assert_eq!(host.editor_state().document_revision(), rev);
}

#[test]
fn bundled_file_menu_allows_tab_navigation_and_save_as_but_not_save() {
    use op_editor_core::FileAction;
    use op_editor_ui::widgets::file_menu::FileMenuChoice;
    let mut host = open();
    for (choice, pending) in [
        (FileMenuChoice::Save, None),
        (FileMenuChoice::SaveAs, Some(FileAction::SaveAs)),
        (FileMenuChoice::OpenFile, Some(FileAction::Open)),
        (
            FileMenuChoice::OpenBundledLibrary,
            Some(FileAction::OpenBundledLibrary),
        ),
    ] {
        host.activate_editor_file_choice(choice);
        assert_eq!(
            host.editor_state_mut().editor_ui.pending_file_action.take(),
            pending
        );
    }
}

#[test]
fn bundled_workspace_keeps_real_sessions_and_model_gated_send() {
    let mut host = open();
    let chat_rect = host.ai_chat_rect(W, H).expect("the real Chat surface");
    let title = chat_rect.origin + Point2D::new(22.0, 21.5);
    assert_eq!(
        AIChatPlaceholder::from_editor(host.editor_state()).hit_test(chat_rect, title),
        Some(AIChatHit::PinnedHeader(PinnedChatControl::Sessions))
    );
    assert!(host.apply_click(title.x, title.y, W, H));
    assert!(host.editor_state().editor_ui.pinned_chat_header.menu_open);
    assert!(host.apply_click(title.x, title.y, W, H));
    assert!(!host.editor_state().editor_ui.pinned_chat_header.menu_open);
    let before = host.editor_state().doc.clone();
    host.editor_state_mut().chat.focus_input_at_end(0);
    host.editor_state_mut()
        .chat
        .set_input_text("What is the field log?");
    assert!(!host.apply_send());
    assert!(host.editor_state().chat.pending_send.is_none());
    host.editor_state_mut()
        .chat
        .available_models
        .push(ModelEntry::new(
            AgentProvider::CodexCli,
            "fixture-model",
            "Fixture Model",
        ));
    assert!(host.apply_send());
    assert_eq!(
        host.editor_state().chat.pending_send.as_deref(),
        Some("What is the field log?")
    );
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(
        op_editor_ui::accessibility_regions::PINNED_COMPOSER_ACTION_ID,
        false,
    ));
    assert!(host.editor_state().chat.pending_stop_chat);
    assert_eq!(host.editor_state().doc, before);
}
