use super::*;
use op_editor_core::component_variants::set_for_component;
use op_editor_core::PenNodeExt;
use op_editor_ui::widgets::host_canvas_geometry as geometry;
use op_editor_ui::workspace_accessibility::COMPONENTS_TAB_ID;
use op_editor_ui::Point2D;

const NATIVE: &str = include_str!("../../../../docs/testing/r273-pen-variant-files/variants.pen");
const W: f32 = 1280.0;
const H: f32 = 900.0;

fn card(app: &mut DesktopApp) -> (u64, Point2D) {
    let tree = app.host.accessibility_tree_update(W, H);
    let (id, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Insert instance: Checkout states"))
        .expect("native variant set is a single Components card");
    let bounds = node.bounds().expect("card has physical bounds");
    (
        id.0,
        Point2D::new(
            ((bounds.x0 + bounds.x1) * 0.5) as f32,
            ((bounds.y0 + bounds.y1) * 0.5) as f32,
        ),
    )
}

fn added_refs(app: &DesktopApp) -> Vec<NodeId> {
    app.host
        .editor_state()
        .active_children()
        .iter()
        .filter_map(|node| {
            (matches!(node, PenNode::Ref(_)) && node.id_str().starts_with('n'))
                .then(|| NodeId::new(node.id_str()))
        })
        .collect()
}

#[test]
fn desktop_component_card_places_native_variant_refs_through_save_and_cold_open() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("rail.pen");
    fs::write(&path, NATIVE).unwrap();
    let mut desktop = app();
    assert!(desktop.open_document_tab(path.clone()));
    assert!(!desktop.host.has_linked_pen_projection());
    {
        let state = desktop.host.editor_state_mut();
        state.editor_ui.locale = op_editor_core::Locale::EnUs;
        state.editor_ui.sidebar_open = true;
        state.set_single_selection(NodeId::new("buttons"));
    }
    desktop.host.accessibility_tree_update(W, H);
    assert!(desktop.host.apply_a11y_action(COMPONENTS_TAB_ID, false));
    let (card_id, _) = card(&mut desktop);
    assert!(desktop.host.apply_a11y_action(card_id, false));
    let one = added_refs(&desktop);
    assert_eq!(one.len(), 1);
    assert_eq!(
        desktop.host.editor_state().selection.anchor.as_str(),
        "buttons"
    );

    let (_, origin) = card(&mut desktop);
    let available = geometry::usable_canvas_rect(desktop.host.editor_state(), W, H);
    let drop = available.origin + available.size * 0.56;
    let center =
        geometry::canvas_doc_point(desktop.host.editor_state(), drop.x, drop.y, W, H).unwrap();
    assert!(desktop.host.apply_press(origin.x, origin.y, W, H));
    assert!(desktop.host.component_placement_captured());
    assert!(desktop.host.apply_cursor_move(drop.x, drop.y));
    assert_eq!(added_refs(&desktop), one);
    assert!(desktop.host.apply_release_with_viewport(W, H));
    let two = added_refs(&desktop);
    assert_eq!(two.len(), 2);
    let drag = two.into_iter().find(|id| id != &one[0]).unwrap();
    assert_eq!(rgb(&mut desktop, drag.as_str()), [0x16, 0x4e, 0xb4]);
    {
        let state = desktop.host.editor_state_mut();
        state.set_single_selection(drag.clone());
        let PenNode::Ref(placed) = state.selected_node().unwrap() else {
            panic!("linked Ref")
        };
        assert_eq!(placed.target, "default-button");
        assert_eq!(placed.base.x, Some(f64::from(center.x) - 74.0));
        assert_eq!(placed.base.y, Some(f64::from(center.y) - 26.0));
        let (_, set) = set_for_component(&state.doc, &placed.target).unwrap();
        let size = set
            .axes
            .iter()
            .position(|axis| axis.name == "Size")
            .unwrap();
        let tone = set
            .axes
            .iter()
            .position(|axis| axis.name == "Tone")
            .unwrap();
        assert!(state.set_instance_variant_axis(size, 1));
        assert!(state.set_instance_variant_axis(tone, 1));
        assert!(state.set_variant_instance_text(0, "Confirm checkout"));
    }
    desktop.host.mark_editor_state_dirty();
    assert_eq!(rgb(&mut desktop, drag.as_str()), [0x17, 0x80, 0x51]);
    assert_eq!(fs::read_to_string(&path).unwrap(), NATIVE);
    route(&mut desktop, FileAction::Save);
    let saved = fs::read_to_string(&path).unwrap();
    let raw: Value = serde_json::from_str(&saved).unwrap();
    let rows = raw["children"][0]["children"].as_array().unwrap();
    for (id, chosen) in [(&one[0], false), (&drag, true)] {
        let row = rows.iter().find(|row| row["id"] == id.as_str()).unwrap();
        assert_eq!(row["ref"], "buttons");
        assert_eq!(row.get("variant").is_some(), chosen);
        assert!(row.get("children").is_none());
        if chosen {
            assert_eq!(row["variant"], json!({"Tone":"Accent","Size":"Large"}));
            assert_eq!(
                row["descendants"]["large-caption"]["content"],
                "Confirm checkout"
            );
        }
    }
    let live = desktop.host.editor_state().doc.clone();
    let mut cold = app();
    assert!(cold.open_document_tab(path.clone()));
    assert_eq!(cold.host.editor_state().doc, live);
    assert_eq!(rgb(&mut cold, drag.as_str()), [0x17, 0x80, 0x51]);
    assert_eq!(rgb(&mut cold, one[0].as_str()), [0x16, 0x4e, 0xb4]);
    cold.host.editor_state_mut().set_single_selection(drag);
    assert!(cold
        .host
        .editor_state_mut()
        .set_variant_instance_text(0, "Confirm and pay"));
    route(&mut cold, FileAction::Save);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        saved.replacen("Confirm checkout", "Confirm and pay", 1)
    );

    if let Some(output) = std::env::var_os("OP_R286_OUTPUT") {
        let output = PathBuf::from(output);
        fs::create_dir_all(&output).unwrap();
        fs::copy(path, output.join("placed-variants.pen")).unwrap();
    }
}
