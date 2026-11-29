use std::collections::BTreeMap;
use std::sync::Arc;

use jian_ops_schema::node::PenNode;
use op_editor_core::{EditorState, Locale};
use op_editor_ui::workspace_accessibility::{COMPONENTS_TAB_ID, LIBRARIES_TAB_ID};
use op_pen_loader::payload::linked_pen::{source_slices, LinkedPenDocument};

use super::*;

const CONSUMER: &str = include_str!("../../../op-pen-loader/fixtures/linked-pen/consumer.pen");
const SOURCE: &[u8] = include_bytes!("../../../op-pen-loader/fixtures/linked-pen/v.lib.pen");
const VIEW: (f32, f32) = (820.0, 760.0);

fn host(pending_save: bool) -> WidgetHost {
    let raw: Arc<[u8]> = Arc::from(CONSUMER.as_bytes());
    let doc = op_pen_loader::load_canonical(CONSUMER).unwrap().value;
    let sources = BTreeMap::from([("v".to_string(), Arc::from(SOURCE))]);
    let catalogue = LinkedPenDocument::parse(&raw)
        .unwrap()
        .library_catalogue(&source_slices(&sources))
        .unwrap();
    let canvas = LinkedPenCanvas::new(
        Arc::clone(&raw),
        Arc::new(doc.clone()),
        sources,
        catalogue,
        None,
    );
    let mut host = WidgetHost::new();
    host.replace_editor_state(EditorState::from_document(doc));
    host.editor_state_mut().editor_ui.locale = Locale::EnUs;
    host.editor_state_mut().editor_ui.sidebar_open = true;
    host.editor_state_mut().editor_ui.home.hide();
    host.mount_web_pen(Some(WebPenSnapshot {
        binding_id: "synthetic-test-binding".into(),
        picker: true,
        pending_save,
        native_save: false,
        canvas: Some(canvas.snapshot(&LinkedPenSavedRevision::opening(raw))),
    }));
    host
}

fn id(host: &mut WidgetHost, label: &str) -> u64 {
    host.accessibility_tree_update(VIEW.0, VIEW.1)
        .nodes
        .into_iter()
        .find_map(|(id, node)| (node.label() == Some(label)).then_some(id.0))
        .unwrap_or_else(|| panic!("missing accessible {label}"))
}

#[test]
fn linked_origin_places_a_real_ref_with_a_detached_scene_and_keeps_pending_link_dirty() {
    let mut host = host(true);
    host.accessibility_tree_update(VIEW.0, VIEW.1);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    id(&mut host, "Insert instance: card"); // local origin is still present
    let origin = host
        .accessibility_tree_update(VIEW.0, VIEW.1)
        .nodes
        .into_iter()
        .find_map(|(id, node)| (node.description() == Some("v:card")).then_some(id.0))
        .expect("qualified source component");
    let before = host.editor_state().doc.clone();
    assert!(host.apply_a11y_action(origin, false));
    let Some(PenNode::Ref(reference)) = host.editor_state().selected_node() else {
        panic!("expected reference, never a copied source");
    };
    assert_eq!(reference.target, "v:card");
    assert!(reference.children.is_none());
    let instance_id = reference.base.id.clone();
    host.refresh_layout_scene();
    assert!(host
        .layout_scene
        .active_page()
        .unwrap()
        .find(&instance_id)
        .is_some());
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert!(
        host.editor_state().is_dirty(),
        "undoing placement must not undo the staged manifest"
    );
    let saved = host.linked_pen_save_receipt().unwrap();
    host.acknowledge_linked_pen_save(saved);
    assert!(!host.editor_state().is_dirty());
}

#[test]
fn locate_confirmation_routes_cancel_and_activation_and_drops_old_document_scope() {
    let mut host = host(false);
    host.accessibility_tree_update(VIEW.0, VIEW.1);
    assert!(host.apply_a11y_action(LIBRARIES_TAB_ID, false));
    let add = id(&mut host, "Add linked Pen library");
    let missing = id(&mut host, "alt.lib.pen");
    assert!(host.apply_a11y_action(missing, false));
    let cancel = id(&mut host, "Cancel");
    assert!(!host.apply_a11y_action(add, false));
    assert!(host.apply_a11y_action(cancel, false));
    assert!(!host.has_pending_web_pen_pick());
    assert!(host.apply_a11y_action(missing, false));
    let locate = id(&mut host, "Locate alt.lib.pen");
    assert!(host.apply_a11y_action(locate, false));
    let pick = host.begin_web_pen_pick().unwrap();
    assert!(matches!(&pick, LinkedLibraryPickRequest::Locate(library) if library.alias == "alt"));
    assert!(host.web_pen_pick_is_current(&pick));
    host.replace_editor_state(EditorState::starter());
    assert!(!host.web_pen_pick_is_current(&pick));
    assert!(!host.apply_a11y_action(add, false));
    assert!(!host.linked_pen_requires_native_save());
}
