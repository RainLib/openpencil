//! Exercise the real scoped widget request, with only the OS picker injected.

use std::fs;

use op_editor_core::{CollabConnectionPhase, NodeId};
use op_editor_ui::workspace_accessibility::{COMPONENTS_TAB_ID, LIBRARIES_TAB_ID};

use super::*;

#[path = "linked_library_locate_tests.rs"]
mod locate;

const W: f32 = 1280.0;
const H: f32 = 1130.0;
const CONSUMER: &[u8] = br#"{
  "version":"2.26",
  "future":{"text":"leave these bytes alone"},
  "children":[{"type":"rectangle","id":"anchor","width":12,"height":8}]
}
"#;
const LIBRARY: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/v.lib.pen");

fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let consumer = root.path().join("consumer.pen");
    let source = root.path().join("v.lib.pen");
    fs::write(&consumer, CONSUMER).unwrap();
    fs::write(&source, LIBRARY).unwrap();
    (root, consumer, source)
}

fn app() -> DesktopApp {
    crate::test_config_root::guard_user_config();
    DesktopApp::new(None)
}

fn libraries(app: &mut DesktopApp) {
    let ui = &mut app.host.editor_state_mut().editor_ui;
    ui.locale = op_i18n::Locale::EnUs;
    ui.sidebar_open = true;
    ui.home.hide();
    ui.workspace.enter_professional();
    app.sync_document_tab_view();
    app.host.accessibility_tree_update(W, H);
    assert!(app.host.apply_a11y_action(LIBRARIES_TAB_ID, false));
}

fn add_button(app: &mut DesktopApp) -> Option<u64> {
    app.host
        .accessibility_tree_update(W, H)
        .nodes
        .into_iter()
        .find_map(|(id, node)| (node.label() == Some("Add linked Pen library")).then_some(id.0))
}

fn shown_as_edited(app: &DesktopApp, id: DocumentTabId) -> bool {
    app.host
        .editor_state()
        .editor_ui
        .document_tabs
        .as_ref()
        .unwrap()
        .tabs
        .iter()
        .find(|tab| tab.id == id)
        .unwrap()
        .edited
}

#[test]
fn linked_library_picker_cancel_and_invalid_selection_leave_the_tab_and_bytes_alone() {
    let (root, consumer, source) = fixture();
    let mut app = app();
    assert!(app.open_document_tab(consumer.clone()));
    libraries(&mut app);
    let button = add_button(&mut app).expect("a saved consumer can add its first library");
    assert!(app.active_linked_pen().is_none());
    let before = app.host.editor_state().doc.clone();
    let path = app.current_path.clone();
    let revision = app.host.editor_state().document_revision();
    let tab = app.document_tabs.active.unwrap();
    assert!(app.host.apply_a11y_action(button, false));
    assert!(!app
        .drain_linked_library_pick_with(|dir, _| {
            assert_eq!(dir, root.path().canonicalize().unwrap());
            None
        })
        .unwrap());

    let invalid = root.path().join("not-a-library.pen");
    fs::write(&invalid, CONSUMER).unwrap();
    assert!(app.host.apply_a11y_action(button, false));
    let (selected, error) = app
        .drain_linked_library_pick_with(|_, _| Some(invalid.clone()))
        .unwrap_err();
    assert_eq!(selected, invalid);
    assert!(matches!(error, LinkedPenSessionError::File { .. }));
    assert_eq!(app.current_path, path);
    assert_eq!(app.document_tabs.active, Some(tab));
    assert_eq!(
        app.host.editor_state().editor_ui.slides_panel.tab,
        LeftPanelTab::Libraries
    );
    assert_eq!(app.host.editor_state().doc, before);
    assert_eq!(app.host.editor_state().document_revision(), revision);
    assert!(!app.document_is_dirty() && !shown_as_edited(&app, tab));
    assert!(!app.has_active_linked_pen());
    assert_eq!(fs::read(&consumer).unwrap(), CONSUMER);
    assert_eq!(fs::read(&source).unwrap(), LIBRARY);

    // An incompatible unsaved canvas edit must never be discarded to stage.
    let state = app.host.editor_state_mut();
    assert!(state.start_rename_layer(NodeId::new("anchor")));
    state
        .ui
        .layer_rename
        .as_mut()
        .unwrap()
        .input
        .set_text("Keep this draft");
    assert!(state.rename_commit());
    let edited = app.host.editor_state().doc.clone();
    assert!(app.host.apply_a11y_action(button, false));
    assert!(matches!(
        app.drain_linked_library_pick_with(|_, _| Some(source.clone())),
        Err((_, LinkedPenSessionError::ConsumerEdited(_)))
    ));
    assert_eq!(app.host.editor_state().doc, edited);
    assert!(app.document_is_dirty());
    assert!(!app.has_active_linked_pen());
    assert_eq!(fs::read(&consumer).unwrap(), CONSUMER);
}

#[test]
fn linked_library_picker_stages_through_undo_and_tab_close_until_ordinary_save() {
    let (_root, consumer, source) = fixture();
    let mut app = app();
    assert!(app.open_document_tab(consumer.clone()));
    libraries(&mut app);
    let tab = app.document_tabs.active.unwrap();
    let button = add_button(&mut app).unwrap();
    assert!(app.host.apply_a11y_action(button, true));
    {
        let state = app.host.editor_state_mut();
        state.viewport.pan(32.0, 41.0);
        state.set_single_selection(NodeId::new("anchor"));
        state
            .editor_ui
            .left_assets
            .search
            .set_text("preserve the component query");
    }
    let pose = app.host.editor_state().viewport;
    let before = app.host.editor_state().doc.clone();
    assert!(app.host.apply_a11y_action(button, false));
    assert!(app
        .drain_linked_library_pick_with(|_, _| Some(source.clone()))
        .unwrap());
    let state = app.host.editor_state();
    assert_eq!(state.doc, before);
    assert_eq!(state.viewport, pose);
    assert_eq!(state.selection.anchor, NodeId::new("anchor"));
    assert_eq!(
        state.editor_ui.left_assets.search.text(),
        "preserve the component query"
    );
    assert_eq!(state.editor_ui.slides_panel.tab, LeftPanelTab::Libraries);
    assert_eq!(app.document_tabs.active, Some(tab));
    assert_eq!(
        app.current_path.as_deref(),
        Some(consumer.canonicalize().unwrap().as_path())
    );
    assert!(app.has_pending_active_library_links());
    assert!(app.guard_linked_library_target(&source).is_err());
    assert_eq!(fs::read(&consumer).unwrap(), CONSUMER);
    assert_eq!(fs::read(&source).unwrap(), LIBRARY);
    let tree = app.host.accessibility_tree_update(W, H);
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("v.lib.pen (lib) · 1")));

    // Insert a real library instance, not an artificial revision bump.
    assert!(app.host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    app.host
        .editor_state_mut()
        .editor_ui
        .left_assets
        .search
        .set_text("");
    let tree = app.host.accessibility_tree_update(W, H);
    let (component, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.description() == Some("lib:card"))
        .unwrap();
    assert!(app.host.apply_a11y_action(component.0, false));
    assert!(app.host.editor_state().is_dirty());
    assert!(app.host.apply_undo());
    assert_eq!(app.host.editor_state().doc, before);
    assert!(!app.host.editor_state().is_dirty());
    app.sync_document_tab_view();
    assert!(app.document_is_dirty() && shown_as_edited(&app, tab));

    assert_eq!(
        app.dispatch_document_tab_action(FileAction::New),
        Some(true)
    );
    assert!(shown_as_edited(&app, tab));
    let mut asked = false;
    assert!(!app.confirm_parked_document_close_with(
        tab,
        |_, _| {
            asked = true;
            Some(message_dialog::Choice::Cancel)
        },
        |_| panic!("not a Save As")
    ));
    assert!(asked);
    assert_eq!(
        app.dispatch_document_tab_action(FileAction::ActivateDocumentTab(tab)),
        Some(true)
    );
    assert!(app.has_pending_active_library_links());
    assert_eq!(app.host.editor_state().doc, before);
    assert_eq!(fs::read(&consumer).unwrap(), CONSUMER);

    app.host.editor_state_mut().editor_ui.pending_file_action = Some(FileAction::Save);
    assert!(app.drain_editor_file_action());
    assert!(!app.document_is_dirty() && !shown_as_edited(&app, tab));
    let saved = fs::read(&consumer).unwrap();
    assert_eq!(
        saved,
        std::str::from_utf8(CONSUMER)
            .unwrap()
            .replacen('{', r#"{"imports":{"lib":"v.lib.pen"},"#, 1)
            .as_bytes()
    );
    assert_eq!(fs::read(&source).unwrap(), LIBRARY);
    let (_, reopened) = LinkedPenSession::open_if_linked(&consumer, op_i18n::Locale::EnUs)
        .unwrap()
        .unwrap();
    assert_eq!(reopened.library_catalogue()[0].relative_uri, "v.lib.pen");
    assert!(!reopened.has_pending_library_links());
}

#[test]
fn linked_library_picker_drops_stale_grants_and_hides_on_unsupported_files() {
    let (root, consumer, source) = fixture();
    let canonical = root.path().join("canonical.pen");
    fs::write(&canonical, br#"{"version":"1.2","children":[]}"#).unwrap();
    assert!(saved_native_consumer(&canonical).is_none());
    assert!(saved_native_consumer(&source).is_none());
    let mut app = app();
    assert!(app.open_document_tab(consumer.clone()));
    libraries(&mut app);
    let tab = app.document_tabs.active.unwrap();
    let button = add_button(&mut app).unwrap();
    assert!(app.host.apply_a11y_action(button, false));
    app.host.editor_state_mut().editor_ui.collab.phase = CollabConnectionPhase::Joining;
    assert!(!app
        .drain_linked_library_pick_with(|_, _| panic!("joining must not open a picker"))
        .unwrap());
    assert_eq!(add_button(&mut app), None);
    app.host.editor_state_mut().editor_ui.collab.phase = CollabConnectionPhase::Idle;
    assert!(app.host.apply_a11y_action(button, false));
    assert!(app.open_document_tab(canonical));
    libraries(&mut app);
    assert_eq!(add_button(&mut app), None);
    assert!(!app
        .drain_linked_library_pick_with(|_, _| panic!("no request from the old tab"))
        .unwrap());
    assert_eq!(
        app.dispatch_document_tab_action(FileAction::ActivateDocumentTab(tab)),
        Some(true)
    );
    libraries(&mut app);
    assert_ne!(add_button(&mut app).unwrap(), button);
    assert!(!app.host.apply_a11y_action(button, false));
    assert_eq!(fs::read(&consumer).unwrap(), CONSUMER);
    assert_eq!(fs::read(&source).unwrap(), LIBRARY);
}
