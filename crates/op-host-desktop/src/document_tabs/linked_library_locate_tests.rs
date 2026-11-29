//! Real desktop input, tab and Save routes. Only the OS selection is injected.

use accesskit::{Action, Node, Role, TreeUpdate};
use jian_ops_schema::node::PenNode;
use op_editor_core::{AuthenticatedCollabSession, CollabAvailability, CollabUiRole};
use op_editor_ui::{layout_scene::SceneNode, Point2D};
use sha2::{Digest, Sha256};
use winit::keyboard::{Key, NamedKey};

use super::*;

const LINKED: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/consumer.pen");
const ALT: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/kits/alt.lib.pen");
const MISSING: &str = "v.lib.pen";
const CONFIRM: &str = "Locate v.lib.pen";
const TITLE: &str = "Locate the missing library?";

struct Files {
    root: tempfile::TempDir,
    consumer: PathBuf,
    relocated: PathBuf,
    other: PathBuf,
}

fn missing_library() -> Files {
    let (root, consumer, old) = fixture();
    fs::write(&consumer, LINKED).unwrap();
    let kits = root.path().join("kits");
    fs::create_dir(&kits).unwrap();
    let relocated = kits.join("relocated.lib.pen");
    let other = kits.join("alt.lib.pen");
    fs::rename(old, &relocated).unwrap();
    fs::write(&other, ALT).unwrap();
    Files {
        root,
        consumer,
        relocated,
        other,
    }
}

fn open_consumer(files: &Files) -> DesktopApp {
    let mut desktop = app();
    assert!(desktop.open_document_tab(files.consumer.clone()));
    libraries(&mut desktop);
    assert!(!desktop.document_is_dirty());
    desktop
}

fn tree(app: &mut DesktopApp) -> TreeUpdate {
    app.host.accessibility_tree_update(W, H)
}

fn ax<'a>(update: &'a TreeUpdate, label: &str) -> (u64, &'a Node) {
    update
        .nodes
        .iter()
        .find_map(|(id, node)| (node.label() == Some(label)).then_some((id.0, node)))
        .unwrap_or_else(|| panic!("missing accessible {label}"))
}

fn click(app: &mut DesktopApp, point: Point2D) {
    app.host.apply_cursor_move(point.x, point.y);
    assert!(app.host.apply_press(point.x, point.y, W, H));
    app.host.apply_release_with_viewport(W, H);
}

fn center(node: &Node) -> Point2D {
    let bounds = node.bounds().unwrap();
    Point2D::new(
        ((bounds.x0 + bounds.x1) * 0.5) as f32,
        ((bounds.y0 + bounds.y1) * 0.5) as f32,
    )
}

fn key(app: &mut DesktopApp, key: NamedKey, shift: bool) {
    app.shift_modifier = shift;
    app.handle_key_pressed(&Key::Named(key), None);
    app.shift_modifier = false;
}

fn no_pick(app: &mut DesktopApp) {
    assert!(!app
        .drain_linked_library_pick_with(|_, _| panic!("no OS picker was authorized"))
        .unwrap());
}

fn show_dialog(app: &mut DesktopApp) -> TreeUpdate {
    let row = ax(&tree(app), MISSING).0;
    assert!(app.host.apply_a11y_action(row, false));
    let update = tree(app);
    assert!(ax(&update, TITLE).1.is_modal());
    update
}

fn authorize_pick(app: &mut DesktopApp) {
    let confirm = ax(&show_dialog(app), CONFIRM).0;
    assert!(app.host.apply_a11y_action(confirm, false));
    assert!(!tree(app)
        .nodes
        .iter()
        .any(|(_, n)| n.role() == Role::Dialog));
}

fn rename_draft(app: &mut DesktopApp) {
    let state = app.host.editor_state_mut();
    assert!(state.start_rename_layer(NodeId::new("v-night")));
    state
        .ui
        .layer_rename
        .as_mut()
        .unwrap()
        .input
        .set_text("Uncommitted name");
}

fn draft(app: &DesktopApp) -> Option<&str> {
    Some(
        app.host
            .editor_state()
            .ui
            .layer_rename
            .as_ref()?
            .input
            .text(),
    )
}

#[test]
fn broken_row_click_focus_trap_and_dismissals_leave_the_draft_and_file_alone() {
    let files = missing_library();
    let mut app = open_consumer(&files);
    let update = tree(&mut app);
    let (missing, missing_node) = ax(&update, MISSING);
    let (available, available_node) = ax(&update, "kits/alt.lib.pen (alt) · 1");
    let add = add_button(&mut app).unwrap();
    assert_ne!(missing, add);
    assert_ne!(missing, available);
    assert!(missing_node.supports_action(Action::Click));
    assert_eq!(missing_node.role(), Role::Button);
    assert_eq!(available_node.role(), Role::Label);
    assert!(!available_node.supports_action(Action::Click));
    assert!(!app.host.apply_a11y_action(available, false));
    rename_draft(&mut app);
    let before = app.host.editor_state().doc.clone();
    let revision = app.host.editor_state().document_revision();

    click(&mut app, center(missing_node));
    let modal = tree(&mut app);
    assert_eq!(
        modal.nodes.len(),
        5,
        "window, dialog, and only three actions"
    );
    let (_, dialog) = ax(&modal, TITLE);
    assert!(dialog.is_modal());
    assert!(dialog.description().unwrap().contains(MISSING));
    let (close, _) = ax(&modal, "Close");
    let (cancel, _) = ax(&modal, "Cancel");
    let (locate, _) = ax(&modal, CONFIRM);
    assert_eq!(modal.focus.0, cancel);
    assert!([close, cancel, locate]
        .iter()
        .all(|id| *id != missing && *id != add));
    let narrow = app.host.accessibility_tree_update(220.0, 300.0);
    let panel = ax(&narrow, TITLE).1.bounds().unwrap();
    let left = ax(&narrow, "Cancel").1.bounds().unwrap();
    let right = ax(&narrow, CONFIRM).1.bounds().unwrap();
    assert!(panel.x0 > 0.0 && panel.x1 < 220.0 && left.x1 < right.x0);
    assert!(panel.x0 < left.x0 && right.x1 < panel.x1);
    tree(&mut app);
    no_pick(&mut app);

    for id in [missing, available, add, COMPONENTS_TAB_ID] {
        assert!(!app.host.apply_a11y_action(id, false));
        assert!(!app.host.apply_a11y_action(id, true));
    }
    let viewport = app.host.editor_state().viewport;
    assert!(app.host.apply_wheel(50.0, 450.0, 32.0, W, H));
    assert!(app.host.apply_right_press(600.0, 350.0, W, H));
    assert!(app.host.apply_ime_commit("Do not replace the draft"));
    key(&mut app, NamedKey::Delete, false);
    assert_eq!(app.host.editor_state().viewport, viewport);
    click(&mut app, center(dialog));
    assert_eq!(ax(&tree(&mut app), TITLE).1.role(), Role::Dialog);
    key(&mut app, NamedKey::Tab, false);
    assert_eq!(tree(&mut app).focus.0, locate);
    key(&mut app, NamedKey::Tab, false);
    assert_eq!(tree(&mut app).focus.0, close);
    key(&mut app, NamedKey::Tab, true);
    assert_eq!(tree(&mut app).focus.0, locate);
    key(&mut app, NamedKey::Tab, true);
    assert_eq!(tree(&mut app).focus.0, cancel);
    key(&mut app, NamedKey::Space, false);
    no_pick(&mut app);

    assert!(app.host.apply_a11y_action(missing, true));
    key(&mut app, NamedKey::Enter, false);
    let reopened = tree(&mut app);
    assert_ne!(ax(&reopened, CONFIRM).0, locate);
    assert!(
        !app.host.apply_a11y_action(locate, false),
        "AX action from previous dialog"
    );
    key(&mut app, NamedKey::Escape, false);
    no_pick(&mut app);

    let dialog = show_dialog(&mut app);
    click(&mut app, center(ax(&dialog, "Close").1));
    no_pick(&mut app);
    show_dialog(&mut app);
    click(&mut app, center(missing_node)); // backdrop, not the covered row
    no_pick(&mut app);
    assert!(!app.host.linked_library_locate_owns_input());
    assert_eq!(app.host.editor_state().doc, before);
    assert_eq!(app.host.editor_state().document_revision(), revision);
    assert_eq!(draft(&app), Some("Uncommitted name"));
    assert!(!app.document_is_dirty());
    assert_eq!(fs::read(&files.consumer).unwrap(), LINKED);
}

#[test]
fn confirm_and_picker_cancel_never_change_the_alias_or_mount_a_source() {
    let files = missing_library();
    let mut app = open_consumer(&files);
    rename_draft(&mut app);
    let modal = show_dialog(&mut app);
    click(&mut app, center(ax(&modal, CONFIRM).1));
    assert!(!tree(&mut app)
        .nodes
        .iter()
        .any(|(_, n)| n.role() == Role::Dialog));
    let mut chooser_calls = 0;
    assert!(!app
        .drain_linked_library_pick_with(|dir, title| {
            chooser_calls += 1;
            assert_eq!(dir, files.root.path().canonicalize().unwrap());
            assert_eq!(title, CONFIRM);
            None
        })
        .unwrap());
    assert_eq!(chooser_calls, 1);
    no_pick(&mut app);
    assert!(!app.host.linked_library_locate_owns_input());
    assert!(!app.has_pending_active_library_links());
    assert_eq!(draft(&app), Some("Uncommitted name"));
    assert!(app
        .active_linked_pen()
        .unwrap()
        .library_catalogue()
        .iter()
        .any(|library| {
            library.alias == "v" && !library.available && library.relative_uri == "./v.lib.pen"
        }));
    assert_eq!(fs::read(&files.consumer).unwrap(), LINKED);

    authorize_pick(&mut app);
    assert!(matches!(
        app.drain_linked_library_pick_with(|_, _| Some(files.other.clone())),
        Err((_, LinkedPenSessionError::LibraryAlreadyLinked(_)))
    ));
    assert!(!app.has_pending_active_library_links());
    assert_eq!(draft(&app), Some("Uncommitted name"));
    assert_eq!(fs::read(&files.consumer).unwrap(), LINKED);
}

#[test]
fn missing_rows_with_the_same_basename_keep_distinct_alias_scopes() {
    let files = missing_library();
    let authored =
        std::str::from_utf8(LINKED)
            .unwrap()
            .replacen("kits/alt.lib.pen", "missing/v.lib.pen", 1);
    fs::write(&files.consumer, authored.as_bytes()).unwrap();
    let mut app = open_consumer(&files);
    let update = tree(&mut app);
    let rows: Vec<_> = update
        .nodes
        .iter()
        .filter(|(_, node)| node.label() == Some(MISSING))
        .collect();
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].0, rows[1].0);
    for (uri, alias) in [("./v.lib.pen", "v"), ("missing/v.lib.pen", "alt")] {
        let row = rows
            .iter()
            .find(|(_, node)| node.description().is_some_and(|text| text.ends_with(uri)))
            .unwrap()
            .0;
        assert!(app.host.apply_a11y_action(row.0, false));
        let dialog = app
            .host
            .editor_state()
            .editor_ui
            .left_assets
            .locate_library
            .as_ref()
            .unwrap();
        assert_eq!(dialog.library.alias, alias);
        assert_eq!(dialog.library.relative_uri, uri);
        let update = tree(&mut app);
        assert_eq!(ax(&update, CONFIRM).1.role(), Role::Button);
        key(&mut app, NamedKey::Escape, false);
        no_pick(&mut app);
    }
    assert_eq!(fs::read(&files.consumer).unwrap(), authored.as_bytes());
}

#[test]
fn stale_sidebar_tab_readonly_and_moved_consumer_cannot_apply_a_picker_result() {
    let files = missing_library();
    let mut app = open_consumer(&files);
    let old_row = ax(&tree(&mut app), MISSING).0;
    show_dialog(&mut app);
    app.host.editor_state_mut().editor_ui.sidebar_open = false;
    key(&mut app, NamedKey::Enter, false);
    no_pick(&mut app);
    app.host.editor_state_mut().editor_ui.sidebar_open = true;
    authorize_pick(&mut app);
    app.host.editor_state_mut().editor_ui.sidebar_open = false;
    no_pick(&mut app);
    app.host.editor_state_mut().editor_ui.sidebar_open = true;
    authorize_pick(&mut app);
    {
        let collab = &mut app.host.editor_state_mut().editor_ui.collab;
        collab.availability = CollabAvailability::Ready;
        assert!(collab.set_authenticated_session(
            CollabConnectionPhase::Active,
            AuthenticatedCollabSession {
                session_name: "Read-only review".into(),
                role: CollabUiRole::Viewer,
                share_endpoint: None,
            },
            Vec::new(),
        ));
    }
    no_pick(&mut app);
    let blocked = tree(&mut app);
    let status = ax(&blocked, "./v.lib.pen (v) · Unavailable").1;
    assert!(!status.supports_action(Action::Click));
    assert!(!app.host.apply_a11y_action(old_row, false));
    click(&mut app, center(status));
    no_pick(&mut app);
    assert!(!app.host.linked_library_locate_owns_input());

    app.host.editor_state_mut().editor_ui.collab = Default::default();
    let tab = app.document_tabs.active.unwrap();
    authorize_pick(&mut app);
    assert_eq!(
        app.dispatch_document_tab_action(FileAction::New),
        Some(true)
    );
    libraries(&mut app);
    assert!(!app.host.apply_a11y_action(old_row, false));
    no_pick(&mut app);
    assert_eq!(
        app.dispatch_document_tab_action(FileAction::ActivateDocumentTab(tab)),
        Some(true)
    );
    libraries(&mut app);
    assert_ne!(ax(&tree(&mut app), MISSING).0, old_row);
    assert!(!app.host.apply_a11y_action(old_row, false));

    authorize_pick(&mut app);
    let away = files.consumer.with_extension("away");
    assert!(!app
        .drain_linked_library_pick_with(|_, _| {
            fs::rename(&files.consumer, &away).unwrap();
            Some(files.relocated.clone())
        })
        .unwrap());
    fs::rename(&away, &files.consumer).unwrap();
    assert!(!app.has_pending_active_library_links());
    assert_eq!(fs::read(&files.consumer).unwrap(), LINKED);

    authorize_pick(&mut app);
    let mut external = LINKED.to_vec();
    external.push(b'\n');
    let error = app
        .drain_linked_library_pick_with(|_, _| {
            fs::write(&files.consumer, &external).unwrap();
            Some(files.relocated.clone())
        })
        .unwrap_err();
    assert!(matches!(error.1, LinkedPenSessionError::ExternalChange(_)));
    assert!(!app.has_pending_active_library_links());
    assert_eq!(fs::read(&files.consumer).unwrap(), external);
}

fn digest(path: &Path) -> [u8; 32] {
    Sha256::digest(fs::read(path).unwrap()).into()
}

fn scene<'a>(app: &'a mut DesktopApp, id: &str) -> Option<&'a SceneNode> {
    app.host.layout_scene().active_page().unwrap().find(id)
}

fn assert_both_resolve(app: &mut DesktopApp) {
    for (id, rgb) in [
        ("v-night", [0x11, 0x22, 0x33]),
        ("alt-card", [0xAA, 0x44, 0x00]),
    ] {
        let fill = scene(app, id).unwrap().fill.unwrap();
        assert_eq!(
            [fill.r, fill.g, fill.b].map(|c| (c * 255.0).round() as u8),
            rgb
        );
    }
    let projected = scene(app, "v-night__v:caption").unwrap();
    assert_eq!(projected.text.as_deref(), Some("Keep my note"));
    assert_eq!(projected.font_size, 14.0);
    for (id, target) in [("v-night", "v:card"), ("alt-card", "alt:card")] {
        assert!(matches!(
            op_editor_core::walkers::find_node(app.host.editor_state().active_children(), &NodeId::new(id)),
            Some(PenNode::Ref(reference)) if reference.target == target
        ));
    }
}

#[test]
fn locate_remounts_the_same_alias_only_and_ordinary_save_cold_reopens_it() {
    let files = missing_library();
    let source_hashes = [digest(&files.relocated), digest(&files.other)];
    let mut app = open_consumer(&files);
    assert!(scene(&mut app, "v-night__v:caption").is_none());
    assert!(scene(&mut app, "alt-card__alt:caption").is_some());
    let state = app.host.editor_state_mut();
    assert!(state.start_text_edit(NodeId::new("local-note")));
    assert!(state.text_edit_select_all_now(100));
    assert!(state.text_edit_insert("Still in my draft", 100));
    app.host.mark_editor_state_dirty();
    let edited = app.host.editor_state().doc.clone();
    let revision = app.host.editor_state().document_revision();
    let modal = show_dialog(&mut app);
    assert_eq!(modal.focus.0, ax(&modal, "Cancel").0);
    key(&mut app, NamedKey::Tab, false);
    key(&mut app, NamedKey::Enter, false);
    assert!(!tree(&mut app)
        .nodes
        .iter()
        .any(|(_, n)| n.role() == Role::Dialog));
    assert!(app
        .drain_linked_library_pick_with(|_, title| {
            assert_eq!(title, CONFIRM);
            Some(files.relocated.clone())
        })
        .unwrap());
    assert_eq!(app.host.editor_state().doc, edited);
    assert_eq!(app.host.editor_state().document_revision(), revision);
    assert_eq!(
        app.host.editor_state().text_edit_content(),
        Some("Still in my draft")
    );
    assert!(app.has_pending_active_library_links() && app.document_is_dirty());
    assert!(app.active_linked_pen().unwrap().issues().is_empty());
    assert!(app
        .active_linked_pen()
        .unwrap()
        .library_catalogue()
        .iter()
        .any(|library| {
            library.alias == "v"
                && library.available
                && library.relative_uri == "kits/relocated.lib.pen"
        }));
    assert_both_resolve(&mut app);
    assert_eq!(fs::read(&files.consumer).unwrap(), LINKED);
    assert_eq!(
        [digest(&files.relocated), digest(&files.other)],
        source_hashes
    );

    app.host.editor_state_mut().editor_ui.pending_file_action = Some(FileAction::Save);
    assert!(app.drain_editor_file_action());
    assert!(!app.document_is_dirty());
    let expected = std::str::from_utf8(LINKED)
        .unwrap()
        .replacen(r#""./v.lib.pen""#, r#""kits/relocated.lib.pen""#, 1)
        .replacen(r#""Draft \u006eote""#, r#""Still in my draft""#, 1);
    assert_eq!(fs::read(&files.consumer).unwrap(), expected.as_bytes());
    assert_eq!(
        [digest(&files.relocated), digest(&files.other)],
        source_hashes
    );

    let mut cold = super::app();
    assert!(cold.open_document_tab(files.consumer));
    assert!(!cold.has_pending_active_library_links());
    assert_both_resolve(&mut cold);
    assert_eq!(
        scene(&mut cold, "local-note").unwrap().text.as_deref(),
        Some("Still in my draft")
    );
}
