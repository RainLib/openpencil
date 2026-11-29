//! Two mounted editor states using the real desktop file-action router.

use super::*;
use op_editor_core::{NodeId, PenNodeExt};

fn isolated_app() -> DesktopApp {
    crate::test_config_root::guard_user_config();
    DesktopApp::new(None)
}

fn active(app: &DesktopApp) -> DocumentTabId {
    app.document_tabs.active.expect("an open document tab")
}

fn action(app: &mut DesktopApp, action: FileAction) {
    assert_eq!(app.dispatch_document_tab_action(action), Some(true));
}

fn edit_starter(app: &mut DesktopApp, label: &str) -> NodeId {
    let state = app.host.editor_state_mut();
    let id = NodeId::new(state.active_children()[0].id_str());
    state.set_single_selection(id.clone());
    rename_layer(state, id.clone(), label);
    id
}

fn rename_layer(state: &mut EditorState, id: NodeId, label: &str) {
    assert!(state.start_rename_layer(id));
    state
        .ui
        .layer_rename
        .as_mut()
        .unwrap()
        .input
        .set_text(label);
    assert!(state.rename_commit());
}

#[test]
fn new_tab_parks_unsaved_document_pose_selection_and_undo() {
    let mut app = isolated_app();
    let first = active(&app);
    let old_frame = edit_starter(&mut app, "Draft A");
    app.host.editor_state_mut().viewport.pan(54.0, -198.0);
    app.host.editor_state_mut().viewport.zoom = 0.67;
    app.host
        .editor_state_mut()
        .chat
        .input
        .set_text("A draft for this document");
    let epoch = app.host.document_epoch();
    let old_doc = app.host.editor_state().doc.clone();
    let old_viewport = app.host.editor_state().viewport;

    action(&mut app, FileAction::New);
    let second = active(&app);
    assert_ne!(second, first);
    assert_eq!(app.host.document_epoch(), epoch + 1);
    assert!(!app.host.editor_state().is_dirty());
    assert_ne!(app.host.editor_state().doc, old_doc);
    edit_starter(&mut app, "Draft B");
    let second_doc = app.host.editor_state().doc.clone();
    let strip = app
        .host
        .editor_state()
        .editor_ui
        .document_tabs
        .as_ref()
        .unwrap();
    assert_eq!(strip.active, second);
    assert_eq!(
        strip.tabs.iter().map(|tab| tab.id).collect::<Vec<_>>(),
        vec![first, second]
    );
    assert!(strip.tabs[0].edited);

    action(&mut app, FileAction::ActivateDocumentTab(first));
    let old = app.host.editor_state();
    assert_eq!(old.doc, old_doc);
    assert_eq!(old.viewport, old_viewport);
    assert_eq!(old.selection.anchor, old_frame);
    assert_eq!(old.chat.input.text(), "A draft for this document");
    assert!(old.is_dirty());
    assert_eq!(app.host.document_epoch(), epoch + 2);
    assert!(app.host.apply_undo());
    assert!(!app.host.editor_state().is_dirty());
    app.sync_document_tab_view();
    assert!(
        !app.host
            .editor_state()
            .editor_ui
            .document_tabs
            .as_ref()
            .unwrap()
            .tabs[0]
            .edited
    );

    action(&mut app, FileAction::ActivateDocumentTab(second));
    assert_eq!(app.host.editor_state().doc, second_doc);
    assert!(app.host.editor_state().is_dirty());
}

fn write_document_at(path: &Path, id: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let data = serde_json::json!({
        "version": "1.2",
        "children": [
            {"type": "rectangle", "id": id, "name": id, "width": 280, "height": 140}
        ]
    });
    std::fs::write(path, data.to_string()).unwrap();
}

fn inactive_board_control(app: &mut DesktopApp) -> (u64, accesskit::Rect) {
    let tree = app
        .host
        .accessibility_tree_update(app.viewport_width, app.viewport_height);
    let (id, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| {
            node.role() == accesskit::Role::Tab
                && node.label() == Some("board.op")
                && node.is_selected() == Some(false)
        })
        .expect("the inactive file is in the actual desktop tab strip");
    (id.0, node.bounds().unwrap())
}

#[test]
fn same_named_documents_have_distinct_bindings_and_save_to_the_active_file_only() {
    let scratch = tempfile::tempdir().unwrap();
    let left = scratch.path().join("first/board.op");
    let right = scratch.path().join("second/board.op");
    write_document_at(&left, "left-board");
    write_document_at(&right, "right-board");
    let unchanged = std::fs::read(&right).unwrap();
    let mut app = isolated_app();
    assert!(app.open_document_tab(left.clone()));
    let first = active(&app);
    assert!(app.open_document_tab(right.clone()));
    let second = active(&app);
    assert_ne!(first, second);

    let (_, bounds) = inactive_board_control(&mut app);
    assert!(app.host.apply_press(
        ((bounds.x0 + bounds.x1) * 0.5) as f32,
        ((bounds.y0 + bounds.y1) * 0.5) as f32,
        app.viewport_width,
        app.viewport_height,
    ));
    assert!(app.drain_editor_file_action());
    assert_eq!(active(&app), first);
    assert_eq!(app.current_path.as_deref(), Some(left.as_path()));
    let count = app.document_tabs.slots.len();
    assert!(app.open_document_tab(left.clone()));
    assert_eq!(
        app.document_tabs.slots.len(),
        count,
        "reopening an active path must not duplicate it"
    );
    rename_layer(
        app.host.editor_state_mut(),
        NodeId::new("left-board"),
        "Revised",
    );
    assert!(app.request_background_save());
    assert!(app.finish_background_saves());
    let disk = std::fs::read_to_string(&left).unwrap();
    let loaded = EditorState::from_document(jian_ops_schema::load_str(&disk).unwrap().value);
    assert_eq!(
        loaded.active_children()[0].base().name.as_deref(),
        Some("Revised")
    );
    assert_eq!(std::fs::read(&right).unwrap(), unchanged);

    let (node, _) = inactive_board_control(&mut app);
    assert!(app.host.apply_a11y_action(node, true));
    assert!(app.host.apply_a11y_action(node, false));
    assert!(app.drain_editor_file_action());
    assert_eq!(active(&app), second);
    assert_eq!(app.current_path.as_deref(), Some(right.as_path()));
    assert!(!app.host.editor_state().is_dirty());
    assert!(app.host.editor_state().history.past.is_empty());
}

#[test]
fn inactive_close_cancel_is_non_destructive_and_save_as_reopens() {
    let scratch = tempfile::tempdir().unwrap();
    let parked_path = scratch.path().join("parked.op");
    let mut app = isolated_app();
    let first = active(&app);
    edit_starter(&mut app, "Parked edit");
    action(&mut app, FileAction::New);
    let second = active(&app);
    let second_doc = app.host.editor_state().doc.clone();

    assert!(!app.confirm_parked_document_close_with(
        first,
        |_, _| Some(message_dialog::Choice::Cancel),
        |_| panic!("no picker on Cancel"),
    ));
    assert_eq!(active(&app), second);
    assert!(!parked_path.exists());
    assert!(app.confirm_parked_document_close_with(
        first,
        |_, _| Some(message_dialog::Choice::Yes),
        |_| Some(parked_path.clone()),
    ));
    let snapshot = std::fs::read_to_string(&parked_path).unwrap();
    assert!(snapshot.contains("Parked edit"));
    action(&mut app, FileAction::CloseDocumentTab(first));
    assert_eq!(active(&app), second);
    assert_eq!(app.host.editor_state().doc, second_doc);

    assert!(app.open_document_tab(parked_path));
    assert_ne!(active(&app), first, "closed IDs are never reused");
    assert!(!app.host.editor_state().is_dirty());
    assert_eq!(
        app.host.editor_state().active_children()[0]
            .base()
            .name
            .as_deref(),
        Some("Parked edit")
    );
}

#[test]
fn closing_last_clean_tab_shows_home_without_claiming_a_document_is_open() {
    let mut app = isolated_app();
    let first = active(&app);
    action(&mut app, FileAction::CloseDocumentTab(first));
    assert!(app.host.home_visible());
    assert!(app.document_tabs.active.is_none());
    assert!(app.document_tabs.slots.is_empty());
    assert!(app.current_path.is_none());
    assert!(app.host.editor_state().editor_ui.document_tabs.is_none());

    action(&mut app, FileAction::New);
    assert_ne!(active(&app), first);
    assert_eq!(app.document_tabs.slots.len(), 1);
}

#[test]
fn pointer_motion_and_release_after_switch_do_not_pan_the_new_tab() {
    let mut app = isolated_app();
    let first = active(&app);
    action(&mut app, FileAction::New);
    let second = active(&app);
    let second_pose = app.host.editor_state().viewport;
    action(&mut app, FileAction::ActivateDocumentTab(first));

    assert!(app.host.apply_pan_press(650.0, 590.0));
    assert!(app.host.apply_cursor_move(690.0, 620.0));
    let moved_pose = app.host.editor_state().viewport;
    action(&mut app, FileAction::ActivateDocumentTab(second));
    app.host.apply_cursor_move(790.0, 680.0);
    app.host
        .apply_release_with_viewport(app.viewport_width, app.viewport_height);
    assert_eq!(app.host.editor_state().viewport, second_pose);

    action(&mut app, FileAction::ActivateDocumentTab(first));
    assert_eq!(app.host.editor_state().viewport, moved_pose);
}
