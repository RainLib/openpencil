use super::WidgetHost;
use op_editor_core::{
    editor_ui_state::chrome::BrowserLibraryMenu, FileAction, NodeId, PenNodeExt, Tool,
};
use op_editor_ui::widgets::file_menu::{FileMenu, FileMenuChoice};

#[test]
fn bundled_library_file_menu_uses_shared_press_and_read_only_dispatch() {
    let mut host = WidgetHost::new();
    let saved = host.editor_state().doc.clone();
    let with_menu = |host: &mut WidgetHost, mode| {
        host.editor_state_mut().editor_ui.browser_library_menu = mode;
        host.editor_state_mut().editor_ui.file_menu_open = true;
    };
    let entry = |host: &WidgetHost| {
        FileMenu::from_editor_ui(&host.editor_state().editor_ui, 0).choice_for_row(4)
    };
    with_menu(&mut host, BrowserLibraryMenu::Unavailable);
    assert_eq!(entry(&host), Some(FileMenuChoice::Save));
    with_menu(&mut host, BrowserLibraryMenu::OpenInNewTab);
    assert_eq!(entry(&host), Some(FileMenuChoice::OpenBundledLibrary));
    host.apply_press(500.0, 500.0, 1280.0, 1130.0); // Establish the same viewport as paint.
    with_menu(&mut host, BrowserLibraryMenu::OpenInNewTab);
    let panel = host.file_menu_rect(1280.0).unwrap();
    let row = FileMenu::from_editor_ui(&host.editor_state().editor_ui, 0)
        .visible_row_rect(panel, 4)
        .unwrap();
    let point = row.origin + row.size * 0.5;
    host.apply_press(point.x, point.y, 1280.0, 1130.0);
    assert_eq!(
        host.editor_state_mut().editor_ui.pending_file_action.take(),
        Some(FileAction::OpenBundledLibrary)
    );
    assert_eq!(host.editor_state().doc, saved);

    let library = host.editor_state().clone().into_bundled_library();
    host.replace_editor_state(library);
    with_menu(&mut host, BrowserLibraryMenu::DownloadCopy);
    let menu = FileMenu::from_editor_ui(&host.editor_state().editor_ui, 0);
    assert_eq!(menu.choice_for_row(0), Some(FileMenuChoice::SaveAs));
    assert!(menu.choice_for_row(1).is_none());
    host.apply_set_tool(Tool::Rect);
    assert_eq!(host.editor_state().tool, Tool::Select);
    host.start_node_drag(80.0, 120.0);
    assert!(host.node_drag.is_none());
    host.editor_state_mut()
        .chat
        .set_input_text("This draft must stay here");
    assert!(!host.begin_chat_send());
    assert!(host.editor_state().chat.pending_send.is_none());
    assert_eq!(
        host.editor_state().chat.input.text(),
        "This draft must stay here"
    );

    let id = NodeId::new(host.editor_state().active_children()[0].id_str());
    host.editor_state_mut().set_single_selection(id);
    assert!(!host.editor_state_mut().delete_selected());
    host.replace_editor_state(op_editor_core::EditorState::new());
    assert!(host.editor_state().is_bundled_library());
    assert_eq!(host.editor_state().doc, saved);
}
