use std::fs;

use jian_ops_schema::node::PenNode;
use op_editor_core::NodeId;
use op_editor_ui::layout_scene::SceneNode;
use op_pen_loader::payload::linked_pen::LinkedPenIssue;
use serde_json::{json, Value};

use super::*;

#[path = "variant_instance_tests.rs"]
mod variant_instances;
#[path = "variant_member_tests.rs"]
mod variant_members;

const CONSUMER: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/consumer.pen");
const V: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/v.lib.pen");
const ALT: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/kits/alt.lib.pen");

fn fixture(root: &Path) -> PathBuf {
    fs::create_dir_all(root.join("kits")).unwrap();
    let path = root.join("consumer.pen");
    fs::write(&path, CONSUMER).unwrap();
    fs::write(root.join("v.lib.pen"), V).unwrap();
    fs::write(root.join("kits/alt.lib.pen"), ALT).unwrap();
    path
}

fn app() -> DesktopApp {
    crate::test_config_root::guard_user_config();
    DesktopApp::new(None)
}

fn route(app: &mut DesktopApp, action: FileAction) {
    app.host.editor_state_mut().editor_ui.pending_file_action = Some(action);
    assert!(app.drain_editor_file_action());
}

fn node<'a>(app: &'a mut DesktopApp, id: &str) -> &'a SceneNode {
    app.host
        .layout_scene()
        .active_page()
        .unwrap()
        .find(id)
        .expect(id)
}

fn rgb(app: &mut DesktopApp, id: &str) -> [u8; 3] {
    let fill = node(app, id).fill.expect("resolved fill");
    [fill.r, fill.g, fill.b].map(|value| (value * 255.0).round() as u8)
}

fn rename_layer(app: &mut DesktopApp, id: &str, label: &str) {
    let state = app.host.editor_state_mut();
    assert!(state.start_rename_layer(NodeId::new(id)));
    state
        .ui
        .layer_rename
        .as_mut()
        .unwrap()
        .input
        .set_text(label);
    assert!(state.rename_commit());
    app.host.mark_editor_state_dirty();
}

fn change_library(root: &Path, fill: &str, font_size: i32) {
    let mut library: Value = serde_json::from_slice(V).unwrap();
    library["variables"]["surface"]["value"][2]["value"] = json!(fill);
    library["variables"]["label-size"]["value"] = json!(font_size);
    library["children"][0]["children"][0]["children"][0]["content"] = json!("Updated library copy");
    fs::write(
        root.join("v.lib.pen"),
        serde_json::to_vec(&library).unwrap(),
    )
    .unwrap();
}

#[test]
fn command_line_file_binds_the_linked_document_in_the_first_tab() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path());
    crate::test_config_root::guard_user_config();
    let mut app = DesktopApp::new(Some(path.clone()));

    assert!(app.apply_initial_file());
    assert!(!app.apply_initial_file());
    assert_eq!(app.document_tabs.slots.len(), 1);
    assert!(app.active_linked_pen().unwrap().issues().is_empty());
    assert_eq!(rgb(&mut app, "v-night"), [0x11, 0x22, 0x33]);
    assert_eq!(rgb(&mut app, "alt-card"), [0xAA, 0x44, 0x00]);
    route(&mut app, FileAction::Save);
    assert_eq!(fs::read(&path).unwrap(), CONSUMER);
}

#[test]
fn component_rail_inserts_pointed_library_refs_and_saves_them_without_copying_sources() {
    use op_editor_ui::widgets::host_canvas_geometry as geometry;
    use op_editor_ui::workspace_accessibility::{COMPONENTS_TAB_ID, LIBRARIES_TAB_ID};
    use op_editor_ui::Point2D;

    const W: f32 = 1280.0;
    const H: f32 = 900.0;
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path());
    let mut app = app();
    assert!(app.open_document_tab(path.clone()));
    {
        let ui = &mut app.host.editor_state_mut().editor_ui;
        ui.locale = op_editor_core::Locale::EnUs;
        ui.sidebar_open = true;
    }
    app.host.accessibility_tree_update(W, H);
    assert!(app.host.apply_a11y_action(LIBRARIES_TAB_ID, false));
    let tree = app.host.accessibility_tree_update(W, H);
    assert!(tree.nodes.iter().any(|(_, node)| node
        .label()
        .is_some_and(|label| label.starts_with("./v.lib.pen (v)"))));
    assert!(tree.nodes.iter().any(|(_, node)| node
        .label()
        .is_some_and(|label| label.starts_with("kits/alt.lib.pen (alt)"))));
    assert!(app.host.apply_a11y_action(COMPONENTS_TAB_ID, false));

    let tree = app.host.accessibility_tree_update(W, H);
    let (v, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.description() == Some("v:card"))
        .expect("the Components tab lists the bound source");
    assert!(app.host.apply_a11y_action(v.0, false));
    let placed_v = app.host.editor_state().selection.anchor.clone();
    assert_eq!(rgb(&mut app, placed_v.as_str()), [0xDD, 0xEE, 0xFF]);

    // The palette adds a Create component row once the inserted reference
    // is selected. Use the new card bounds, not the pre-insert AX snapshot.
    let tree = app.host.accessibility_tree_update(W, H);
    let alt = &tree
        .nodes
        .iter()
        .find(|(_, node)| node.description() == Some("alt:card"))
        .expect("the similarly named source keeps its own target")
        .1;
    let alt = alt.bounds().unwrap();

    let origin = Point2D::new(
        ((alt.x0 + alt.x1) * 0.5) as f32,
        ((alt.y0 + alt.y1) * 0.5) as f32,
    );
    let drop_zone = geometry::usable_canvas_rect(app.host.editor_state(), W, H);
    let drop = drop_zone.origin + drop_zone.size * 0.55;
    let center = geometry::canvas_doc_point(app.host.editor_state(), drop.x, drop.y, W, H).unwrap();
    assert!(app.host.apply_press(origin.x, origin.y, W, H));
    assert!(app.host.component_placement_captured());
    assert!(app.host.apply_cursor_move(drop.x, drop.y));
    assert!(app.host.apply_release_with_viewport(W, H));
    let state = app.host.editor_state();
    let placed_alt = state.selection.anchor.clone();
    let PenNode::Ref(reference) = state.selected_node().unwrap() else {
        panic!("expected an authored external reference, not a copied template");
    };
    assert_eq!(reference.target, "alt:card");
    assert_eq!(reference.base.x, Some(f64::from(center.x) - 62.0));
    assert_eq!(reference.base.y, Some(f64::from(center.y) - 21.0));
    assert!(reference.children.is_none());
    assert_eq!(rgb(&mut app, placed_alt.as_str()), [0xAA, 0x44, 0x00]);
    assert_eq!(fs::read(&path).unwrap(), CONSUMER);

    route(&mut app, FileAction::Save);
    let bytes = fs::read(&path).unwrap();
    let written: Value = serde_json::from_slice(&bytes).unwrap();
    let children = written["children"][0]["children"].as_array().unwrap();
    for (id, target) in [(&placed_v, "v:card"), (&placed_alt, "alt:card")] {
        let reference = children
            .iter()
            .find(|node| node["id"] == id.as_str())
            .unwrap();
        assert_eq!(reference["type"], "ref");
        assert_eq!(reference["ref"], target);
        assert!(reference.get("children").is_none());
    }
    assert!(std::str::from_utf8(&bytes)
        .unwrap()
        .contains(r#""precision": 0.123456789012345678901, "label": "\u00e9""#));
    assert!(app.host.apply_undo());
    route(&mut app, FileAction::Save);
    let undo: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(!undo["children"][0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .any(|node| node["id"] == placed_alt.as_str()));
    assert!(app.host.apply_redo());
    route(&mut app, FileAction::Save);
    assert_eq!(fs::read(&path).unwrap(), bytes);

    let mut reopened = DesktopApp::new(None);
    assert!(reopened.open_document_tab(path));
    assert_eq!(rgb(&mut reopened, placed_v.as_str()), [0xDD, 0xEE, 0xFF]);
    assert_eq!(rgb(&mut reopened, placed_alt.as_str()), [0xAA, 0x44, 0x00]);
    assert_eq!(fs::read(tmp.path().join("v.lib.pen")).unwrap(), V);
    assert_eq!(fs::read(tmp.path().join("kits/alt.lib.pen")).unwrap(), ALT);
}

#[test]
fn desktop_open_save_reopen_uses_native_consumer_and_live_libraries() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path());
    let mut app = app();
    assert!(app.open_document_tab(path.clone()));
    assert!(app.host.has_linked_pen_projection());
    assert!(app.active_linked_pen().unwrap().issues().is_empty());
    assert!(!app.host.editor_state().editor_ui.preserve_authored_geometry);
    let state = app.host.editor_state();
    assert_eq!(state.page_count(), 1);
    for (id, target) in [("v-night", "v:card"), ("alt-card", "alt:card")] {
        assert!(matches!(
            op_editor_core::walkers::find_node(state.active_children(), &NodeId::new(id)),
            Some(PenNode::Ref(reference)) if reference.target == target
        ));
    }
    assert!(op_editor_core::walkers::find_node(
        state.active_children(),
        &NodeId::new("v-night__v:caption")
    )
    .is_none());
    assert_eq!(rgb(&mut app, "v-night"), [0x11, 0x22, 0x33]);
    assert_eq!(rgb(&mut app, "alt-card"), [0xAA, 0x44, 0x00]);
    assert_eq!(node(&mut app, "v-night__v:caption").font_size, 14.0);
    assert!(node(&mut app, "v-night__v:caption").bounds.size.x > 0.0);
    assert_eq!(node(&mut app, "alt-card__alt:caption").font_size, 11.0);
    route(&mut app, FileAction::Save);
    assert_eq!(fs::read(&path).unwrap(), CONSUMER);
    assert!(!path.with_extension("op").exists());

    // The actual native nudge, layer rename and inline typing paths mutate
    // the editor's shadow. The detached canvas follows them before Save.
    app.host
        .editor_state_mut()
        .set_single_selection(NodeId::new("v-night"));
    assert!(app.host.apply_nudge(42.5, 8.25));
    rename_layer(&mut app, "v-night", "Desk instance");
    let state = app.host.editor_state_mut();
    assert!(state.start_text_edit(NodeId::new("local-note")));
    assert!(state.text_edit_select_all_now(100));
    assert!(state.text_edit_insert("Saved local note", 100));
    app.host.mark_editor_state_dirty();
    let bounds = node(&mut app, "v-night").bounds;
    assert_eq!(
        (bounds.origin.x, bounds.origin.y, bounds.size.x),
        (55.0, 18.0, 136.0)
    );
    assert_eq!(
        node(&mut app, "local-note").text.as_deref(),
        Some("Saved local note")
    );

    route(&mut app, FileAction::Save);
    assert!(!app.host.editor_state().is_dirty());
    let expected = std::str::from_utf8(CONSUMER)
        .unwrap()
        .replace(
            r#""id": "v-night", "ref": "v:card", "x": 12, "y": 10"#,
            r#""id": "v-night","name":"Desk instance", "ref": "v:card", "x": 54.5, "y": 18.25"#,
        )
        .replace(
            r#""content": "Draft \u006eote""#,
            r#""content": "Saved local note""#,
        );
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    assert_eq!(fs::read(tmp.path().join("v.lib.pen")).unwrap(), V);
    assert_eq!(fs::read(tmp.path().join("kits/alt.lib.pen")).unwrap(), ALT);

    change_library(tmp.path(), "#294A6B", 19);
    assert_eq!(
        rgb(&mut app, "v-night"),
        [0x11, 0x22, 0x33],
        "mounted sources are stable"
    );
    let tab = app.document_tabs.active.unwrap();
    route(&mut app, FileAction::CloseDocumentTab(tab));
    assert!(app.open_document_tab(path.clone()));
    assert_eq!(rgb(&mut app, "v-night"), [0x29, 0x4A, 0x6B]);
    assert_eq!(rgb(&mut app, "alt-card"), [0xAA, 0x44, 0x00]);
    let caption = node(&mut app, "v-night__v:caption");
    assert_eq!(caption.font_size, 19.0);
    assert_eq!(caption.text.as_deref(), Some("Keep my note"));
    assert_eq!(rgb(&mut app, "v-night__v:caption"), [0xAB, 0xCD, 0x01]);
    assert_eq!(
        node(&mut app, "v-day__v:caption").text.as_deref(),
        Some("Updated library copy")
    );
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
}

#[test]
fn linked_tabs_isolate_equal_aliases_and_parked_save_keeps_native_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let left = fixture(&tmp.path().join("left"));
    let right = fixture(&tmp.path().join("right"));
    change_library(right.parent().unwrap(), "#4477AA", 20);
    let mut app = app();

    assert!(app.open_document_tab(left.clone()));
    let left_tab = app.document_tabs.active.unwrap();
    rename_layer(&mut app, "v-night", "Parked edit");
    assert!(app.open_document_tab(right.clone()));
    let right_tab = app.document_tabs.active.unwrap();
    assert_ne!(left_tab, right_tab);
    assert_eq!(rgb(&mut app, "v-night"), [0x44, 0x77, 0xAA]);

    route(&mut app, FileAction::ActivateDocumentTab(left_tab));
    assert_eq!(rgb(&mut app, "v-night"), [0x11, 0x22, 0x33]);
    assert!(app.host.editor_state().is_dirty());
    route(&mut app, FileAction::ActivateDocumentTab(right_tab));
    assert_eq!(rgb(&mut app, "v-night"), [0x44, 0x77, 0xAA]);
    assert!(app.confirm_parked_document_close_with(
        left_tab,
        |_, _| Some(message_dialog::Choice::Yes),
        |_| { panic!("linked Save must not open a picker") }
    ));
    let left_bytes = fs::read_to_string(&left).unwrap();
    assert!(left_bytes.contains(r#""id": "v-night","name":"Parked edit", "ref": "v:card""#));
    assert_eq!(fs::read(&right).unwrap(), CONSUMER);
    assert_eq!(rgb(&mut app, "v-night"), [0x44, 0x77, 0xAA]);
    assert_eq!(
        fs::read(left.parent().unwrap().join("v.lib.pen")).unwrap(),
        V
    );

    route(&mut app, FileAction::ActivateDocumentTab(left_tab));
    assert!(app.host.apply_undo());
    route(&mut app, FileAction::Save);
    assert_eq!(
        fs::read(&left).unwrap(),
        CONSUMER,
        "undo restores an absent native name"
    );
    assert_eq!(fs::read(&right).unwrap(), CONSUMER);
}

#[test]
fn home_replacement_parks_the_linked_tab_instead_of_rescuing_a_canonical_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path());
    let mut app = app();
    assert!(app.open_document_tab(path.clone()));
    let linked_tab = app.document_tabs.active.unwrap();
    rename_layer(&mut app, "v-night", "Unsaved through Home");

    assert!(app.host.start_fresh_document_for_home());
    assert!(app.drain_replaced_home_document_with(|| panic!(
        "linked Home swap must not request an OP rescue directory"
    )));
    assert_ne!(app.document_tabs.active, Some(linked_tab));
    assert!(app.current_path.is_none());
    assert!(!app.has_active_linked_pen());
    assert_eq!(fs::read(&path).unwrap(), CONSUMER);

    route(&mut app, FileAction::ActivateDocumentTab(linked_tab));
    assert!(app.host.editor_state().is_dirty());
    assert_eq!(rgb(&mut app, "v-night"), [0x11, 0x22, 0x33]);
    route(&mut app, FileAction::Save);
    assert!(fs::read_to_string(&path)
        .unwrap()
        .contains(r#""id": "v-night","name":"Unsaved through Home", "ref": "v:card""#));
}

#[test]
fn linked_save_refuses_unsupported_drafts_external_changes_and_library_targets() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path());
    let mut app = app();
    assert!(app.open_document_tab(path.clone()));

    rename_layer(&mut app, "sheet", "Unsupported container name");
    assert_eq!(rgb(&mut app, "v-night"), [0x11, 0x22, 0x33]);
    assert!(app
        .host
        .editor_state()
        .editor_ui
        .editor_toast
        .as_ref()
        .is_some_and(|notice| notice.i18n_key.contains("linked Pen")));
    assert!(!app.request_background_save());
    assert!(app.host.editor_state().is_dirty());
    assert_eq!(fs::read(&path).unwrap(), CONSUMER);
    assert!(app.host.apply_undo());
    rename_layer(&mut app, "v-night", "Unsaved instance");

    assert!(!app.request_background_save_as_with(|_| None));
    let source = tmp.path().join("v.lib.pen");
    assert!(matches!(
        app.save_active_linked_pen_at(&source),
        Some(Err(LinkedPenSessionError::LibraryTarget(_)))
    ));
    assert!(matches!(
        op_host_services::doc_io::linked_pen::guard_canonical_target(&path),
        Err(LinkedPenSessionError::SessionRequired(_))
    ));
    let external = [CONSUMER, b"\n"].concat();
    fs::write(&path, &external).unwrap();
    let bound = app.current_path.clone().unwrap();
    assert!(matches!(
        app.save_active_linked_pen_at(&bound),
        Some(Err(LinkedPenSessionError::ExternalChange(target))) if target == bound
    ));
    assert!(!app.request_background_save());
    assert!(app.host.editor_state().is_dirty());
    assert_eq!(fs::read(&path).unwrap(), external);
    assert_eq!(fs::read(&source).unwrap(), V);
}

#[test]
fn native_variant_save_as_rebinds_the_real_desktop_tab_without_replacing_state() {
    use op_editor_core::component_variants::set_for_component;

    const NATIVE: &[u8] =
        include_bytes!("../../../../docs/testing/r273-pen-variant-files/variants.pen");
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("variants.pen");
    let output = tmp.path().join("copies");
    fs::create_dir(&output).unwrap();
    fs::write(&source, NATIVE).unwrap();
    let copy = output.join("portable.pen");
    let mut app = app();
    assert!(app.open_document_tab(source.clone()));
    assert!(app.active_linked_pen().is_some());
    assert!(!app.host.has_linked_pen_projection());
    {
        let state = app.host.editor_state_mut();
        state.set_single_selection(NodeId::new("large-instance"));
        let (_, set) = set_for_component(&state.doc, "large-fallback").unwrap();
        let tone = set
            .axes
            .iter()
            .position(|axis| axis.name == "Tone")
            .unwrap();
        assert!(state.set_instance_variant_axis(tone, 0));
        state.chat.input.set_text("Keep this draft");
    }
    app.host.editor_state_mut().viewport.pan(17.0, -31.0);
    let before = app.host.editor_state().doc.clone();
    let viewport = app.host.editor_state().viewport;
    let tab_identity = app.document_tabs.active;
    assert!(app.request_background_save_as_with(|_| Some(copy.clone())));
    let state = app.host.editor_state();
    assert!(!state.is_dirty());
    assert_eq!(state.doc, before);
    assert_eq!(state.viewport, viewport);
    assert_eq!(state.selection.anchor.as_str(), "large-instance");
    assert_eq!(state.chat.input.text(), "Keep this draft");
    assert_eq!(app.document_tabs.active, tab_identity);
    assert_eq!(app.current_path, Some(copy.canonicalize().unwrap()));
    assert_eq!(
        state.editor_ui.file_name_display.as_deref(),
        Some("portable.pen")
    );
    assert_eq!(fs::read(&source).unwrap(), NATIVE);
    let mut cold = DesktopApp::new(None);
    assert!(cold.open_document_tab(copy.clone()));
    assert_eq!(before, cold.host.editor_state().doc);
    if let Some(dir) = std::env::var_os("OP_R285_OUTPUT") {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::copy(&copy, dir.join("portable-variants.pen")).unwrap();
    }
    assert!(app.host.apply_undo());
    assert!(app.request_background_save());
    assert_eq!(fs::read(&copy).unwrap(), NATIVE);
    assert_eq!(fs::read(&source).unwrap(), NATIVE);
}

#[test]
fn native_linked_save_as_keeps_the_projection_and_never_overwrites_an_open_tab() {
    let tmp = tempfile::tempdir().unwrap();
    let source = fixture(tmp.path());
    let occupied = tmp.path().join("other.pen");
    let fork = tmp.path().join("review-copy.pen");
    fs::write(&occupied, CONSUMER).unwrap();
    let mut app = app();
    assert!(app.open_document_tab(occupied.clone()));
    assert!(app.open_document_tab(source.clone()));
    rename_layer(&mut app, "v-night", "Copied review card");
    assert!(!app.request_background_save_as_with(|_| Some(occupied.clone())));
    assert_eq!(fs::read(&occupied).unwrap(), CONSUMER);
    assert!(!app.request_background_save_as_with(|_| Some(tmp.path().join("v.lib.pen"))));
    assert!(app.host.editor_state().is_dirty());
    let active = app.document_tabs.active;

    assert!(app.request_background_save_as_with(|_| Some(fork.clone())));
    assert_eq!(active, app.document_tabs.active);
    assert_eq!(app.current_path, Some(fork.canonicalize().unwrap()));
    assert!(app.host.has_linked_pen_projection());
    assert_eq!(rgb(&mut app, "v-night"), [0x11, 0x22, 0x33]);
    assert!(!app.host.editor_state().is_dirty());
    let bytes = fs::read_to_string(&fork).unwrap();
    assert!(bytes.contains("\"name\":\"Copied review card\""));
    assert_eq!(fs::read(&source).unwrap(), CONSUMER);
    assert_eq!(fs::read(tmp.path().join("v.lib.pen")).unwrap(), V);
    assert_eq!(fs::read(tmp.path().join("kits/alt.lib.pen")).unwrap(), ALT);
    let mut cold = DesktopApp::new(None);
    assert!(cold.open_document_tab(fork));
    assert_eq!(rgb(&mut cold, "v-night"), [0x11, 0x22, 0x33]);
}

#[test]
fn missing_and_over_budget_libraries_are_distinct_open_diagnostics() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path());
    fs::remove_file(tmp.path().join("v.lib.pen")).unwrap();
    let alt_path = tmp.path().join("kits/alt.lib.pen");
    fs::OpenOptions::new()
        .write(true)
        .open(alt_path)
        .unwrap()
        .set_len(op_pen_loader::payload::linked_pen::MAX_DOCUMENT_BYTES as u64 + 1)
        .unwrap();
    let mut app = app();
    assert!(app.open_document_tab(path.clone()));
    let issues = app.active_linked_pen().unwrap().issues();
    assert!(issues
        .iter()
        .any(|issue| matches!(issue, LinkedPenIssue::MissingSource { alias, .. } if alias == "v")));
    assert!(issues.iter().any(
        |issue| matches!(issue, LinkedPenIssue::InvalidSource { alias, error, .. }
        if alias == "alt" && error.contains("byte budget"))
    ));
    let page = app.host.layout_scene().active_page().unwrap();
    assert!(page.find("v-night").is_none() && page.find("alt-card").is_none());
    assert!(page.find("local-card").is_some());
    assert_eq!(fs::read(&path).unwrap(), CONSUMER);
}

#[cfg(unix)]
#[test]
fn linked_open_reports_an_escaping_source_without_loading_it_or_a_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("consumer");
    let path = fixture(&root);
    let outside = tmp.path().join("outside.lib.pen");
    fs::write(&outside, V).unwrap();
    fs::remove_file(root.join("v.lib.pen")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("v.lib.pen")).unwrap();
    fs::write(root.join("undeclared.lib.pen"), V).unwrap();

    let mut app = app();
    assert!(app.open_document_tab(path.clone()));
    assert!(app
        .active_linked_pen()
        .unwrap()
        .issues()
        .iter()
        .any(|issue| matches!(
            issue, LinkedPenIssue::InvalidSource { alias, relative_uri, .. }
                if alias == "v" && relative_uri == "./v.lib.pen"
        )));
    assert!(app
        .host
        .layout_scene()
        .active_page()
        .unwrap()
        .find("v-night")
        .is_none());
    assert_eq!(rgb(&mut app, "alt-card"), [0xAA, 0x44, 0x00]);
    assert_eq!(fs::read(&path).unwrap(), CONSUMER);
    assert_eq!(fs::read(&outside).unwrap(), V);
}
