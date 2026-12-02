use super::*;
use op_editor_core::component_variants::ComponentVariantSet;

const NATIVE: &str = include_str!("../../../../docs/testing/r273-pen-variant-files/variants.pen");
const W: f32 = 1450.0;
const H: f32 = 1029.0;

#[test]
fn desktop_canvas_add_authors_a_native_source_and_save_keeps_the_first_rule() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("native-sources.pen");
    fs::write(&path, NATIVE).unwrap();
    let mut desktop = app();
    assert!(desktop.open_document_tab(path.clone()));
    assert!(!desktop.host.has_linked_pen_projection());
    let state = desktop.host.editor_state_mut();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.set_single_selection(NodeId::new("large-fallback"));
    desktop.host.mark_editor_state_dirty();
    let tree = desktop.host.accessibility_tree_update(W, H);
    let (_, button) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Add variant"))
        .expect("native set presents the actual canvas Add control");
    let bounds = button.bounds().unwrap();
    assert_eq!((bounds.x1 - bounds.x0, bounds.y1 - bounds.y0), (19.0, 19.0));
    let history = desktop.host.editor_state().history.past.len();
    assert!(desktop.host.apply_press(
        ((bounds.x0 + bounds.x1) * 0.5) as f32,
        ((bounds.y0 + bounds.y1) * 0.5) as f32,
        W,
        H,
    ));
    let state = desktop.host.editor_state();
    let id = state.selection.anchor.clone();
    assert_ne!(id.as_str(), "large-fallback");
    assert_eq!(state.history.past.len(), history + 1);
    assert!(!desktop.host.is_dragging_node());
    let _ = desktop.host.apply_release_with_viewport(W, H);
    assert_eq!(desktop.host.editor_state().history.past.len(), history + 1);
    assert_eq!(rgb(&mut desktop, id.as_str()), [0x17, 0x80, 0x51]);
    assert_eq!(rgb(&mut desktop, "large-instance"), [0x17, 0x80, 0x51]);
    assert_eq!(fs::read_to_string(&path).unwrap(), NATIVE);
    route(&mut desktop, FileAction::Save);
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let group = &written["children"][0]["children"][0];
    let member = &group["children"][3];
    assert_eq!(group["type"], "variants");
    assert_eq!(member["id"], id.as_str());
    assert_eq!(member["reusable"], json!({"Size":"Large-2"}));
    assert_eq!(member["children"][0]["content"], "Continue");
    assert_eq!(group["children"][1]["id"], "large-fallback");
    assert_eq!(group["children"][2]["id"], "large-accent");

    let mut cold = app();
    assert!(cold.open_document_tab(path.clone()));
    assert_eq!(rgb(&mut cold, id.as_str()), [0x17, 0x80, 0x51]);
    assert_eq!(rgb(&mut cold, "large-instance"), [0x17, 0x80, 0x51]);
    let state = cold.host.editor_state_mut();
    let group =
        op_editor_core::walkers::find_node(state.active_children(), &NodeId::new("buttons"))
            .expect("authored group after cold open");
    let model = ComponentVariantSet::from_group(group).unwrap();
    assert_eq!(model.members[3].native_template(), None);
    assert_eq!(
        model.matching(&[1, 1]).unwrap().component_id,
        "large-fallback"
    );
    assert_eq!(model.matching(&[1, 2]).unwrap().component_id, id.as_str());
    state.set_single_selection(id);
    assert!(state.canvas_variant_selection().unwrap());
    if let Some(output) = std::env::var_os("OP_R287_OUTPUT") {
        let output = PathBuf::from(output);
        fs::create_dir_all(&output).unwrap();
        fs::copy(path, output.join("appended-variants.pen")).unwrap();
    }
}

#[test]
fn desktop_keeps_source_append_disabled_when_external_libraries_are_mounted() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("linked-variants.pen");
    let native = NATIVE.replacen(
        r#""version": "2.26","#,
        r#""version": "2.26", "imports": {"v":"./v.lib.pen"},"#,
        1,
    );
    fs::write(&path, &native).unwrap();
    fs::write(scratch.path().join("v.lib.pen"), V).unwrap();
    let mut desktop = app();
    assert!(desktop.open_document_tab(path.clone()));
    assert!(desktop.host.has_linked_pen_projection());
    let state = desktop.host.editor_state_mut();
    state.set_single_selection(NodeId::new("buttons"));
    assert_eq!(state.canvas_variant_selection(), Some(false));
    assert!(state.append_component_variant().is_none());
    desktop.host.mark_editor_state_dirty();
    let tree = desktop.host.accessibility_tree_update(W, H);
    assert!(!tree
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("Add variant")));
    route(&mut desktop, FileAction::Save);
    assert_eq!(fs::read_to_string(path).unwrap(), native);
}
