use super::WidgetHostNative;
use op_editor_core::{EditorState, Locale, NodeId, PenNodeExt};
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_editor_ui::workspace_accessibility::{COMPONENTS_TAB_ID, LIBRARIES_TAB_ID};
use op_editor_ui::Point2D;

const FIXTURE: &str = include_str!("../../../../docs/testing/fixtures/editor-left-assets.op");
const W: f32 = 820.0;
const H: f32 = 760.0;

fn host() -> WidgetHostNative {
    let document = jian_ops_schema::load_str(FIXTURE).unwrap().value;
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(document));
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.home.hide();
    ui.locale = Locale::EnUs;
    ui.sidebar_open = true;
    host
}

fn target(host: &mut WidgetHostNative, label: &str) -> (u64, Point2D) {
    host.accessibility_tree_update(W, H)
        .nodes
        .into_iter()
        .find_map(|(id, node)| {
            let bounds = node.bounds()?;
            (node.label() == Some(label)).then_some((
                id.0,
                Point2D::new(
                    ((bounds.x0 + bounds.x1) * 0.5) as f32,
                    ((bounds.y0 + bounds.y1) * 0.5) as f32,
                ),
            ))
        })
        .unwrap_or_else(|| panic!("missing accessible {label}"))
}

fn click(host: &mut WidgetHostNative, point: Point2D) {
    assert!(host.apply_press(point.x, point.y, W, H));
    host.apply_release_with_viewport(W, H);
}

#[test]
fn asset_pointer_and_keyboard_routes_insert_only_the_explicit_linked_origin() {
    let mut host = host();
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    let (_, search) = target(&mut host, "Search components");
    click(&mut host, search);
    assert!(host.apply_ime_commit("pRiMaRy"));
    let (origin, point) = target(&mut host, "Insert instance: Button / Primary");
    let update = host.accessibility_tree_update(W, H);
    assert!(!update
        .nodes
        .iter()
        .any(|(id, node)| id.0 == 1000
            || node.label() == Some("Insert instance: Button / Secondary")));
    let old_doc = host.editor_state().doc.clone();
    assert!(host.apply_press(point.x, point.y, W, H));
    assert_eq!(host.editor_state().doc, old_doc);
    host.apply_cursor_move(point.x, point.y + 70.0);
    host.apply_release_with_viewport(W, H);
    assert_eq!(host.editor_state().doc, old_doc);

    assert!(host.apply_a11y_action(origin, true));
    assert_eq!(host.editor_state().doc, old_doc);
    assert_eq!(
        NavigationHost::apply_editor_navigation_key(
            &mut host,
            "Enter",
            "Enter",
            None,
            (false, false, false),
            false
        ),
        Some(true)
    );
    let selected = host.editor_state().selected_node().unwrap();
    assert_eq!(selected.base().name.as_deref(), Some("Button / Primary"));
    assert!(
        matches!(selected, jian_ops_schema::node::PenNode::Ref(reference) if reference.target == "primary-cta")
    );
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, old_doc);
    assert!(!host.apply_undo());

    assert!(host.apply_a11y_action(LIBRARIES_TAB_ID, false));
    assert!(
        !host.apply_a11y_action(origin, false),
        "stale origin id cannot act in Libraries"
    );
    let (_, kit) = target(&mut host, "Browse kit: OpenPencil Starter");
    click(&mut host, kit);
    assert!(host.editor_state().editor_ui.component_browser_open);
    assert_eq!(
        host.editor_state()
            .editor_ui
            .component_browser_kit_id
            .as_deref(),
        Some("openpencil-starter")
    );
    assert_eq!(host.editor_state().doc, old_doc);
}

#[test]
fn preview_never_routes_a_prior_asset_control_to_the_document() {
    let mut host = host();
    host.accessibility_tree_update(W, H);
    assert!(host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    let (origin, point) = target(&mut host, "Insert instance: Button / Primary");
    let before = host.editor_state().doc.clone();
    host.editor_state_mut()
        .set_single_selection(NodeId::new("board"));
    assert!(host.toggle_preview_with_cached_viewport());
    let update = host.accessibility_tree_update(W, H);
    assert!(!update
        .nodes
        .iter()
        .any(|(id, _)| matches!(id.0, COMPONENTS_TAB_ID | LIBRARIES_TAB_ID) || id.0 == origin));
    assert!(!host.apply_a11y_action(origin, false));
    host.apply_press(point.x, point.y, W, H);
    host.apply_release_with_viewport(W, H);
    assert_eq!(host.editor_state().doc, before);
}
