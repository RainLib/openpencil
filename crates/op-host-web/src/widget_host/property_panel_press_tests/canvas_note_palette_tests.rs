use super::*;
use op_editor_core::{canvas_note, fills::first_solid_fill_hex, Tool};
use op_editor_ui::widgets::property_panel::ShapeAction;

#[test]
fn web_canvas_note_palette_recolors_the_note_and_undo_restores_its_original_fill() {
    let mut host = WidgetHost::new();
    let ui = &mut host.editor_state.editor_ui;
    ui.home.hide();
    ui.workspace.enter_professional();
    host.editor_state.tool = Tool::Note;
    assert!(host.start_create_drag_at(Point2D::new(420., 290.)));
    host.editor_state.text_edit_commit();
    let id = host.editor_state.selection.anchor.clone();
    assert_eq!(
        first_solid_fill_hex(host.editor_state.selected_node().unwrap()),
        Some(canvas_note::DEFAULT_COLOR)
    );
    let blue = PropertyPanelAction::Shape(ShapeAction::NoteColor(5));
    let point = point_for_action(&host, |candidate| candidate == &blue);
    assert!(host.apply_press(point.x, point.y, VIEWPORT_W, VIEWPORT_H));
    assert_eq!(host.editor_state.selection.anchor, id);
    assert_eq!(
        first_solid_fill_hex(host.editor_state.selected_node().unwrap()),
        Some("#AEDEFF")
    );
    assert!(host.editor_state.undo());
    let restored =
        op_editor_core::walkers::find_node(host.editor_state.active_children(), &id).unwrap();
    assert_eq!(
        first_solid_fill_hex(restored),
        Some(canvas_note::DEFAULT_COLOR)
    );
}

#[test]
fn professional_note_inspector_only_edits_authored_corner_overrides() {
    use serde_json::json;

    let mut host = WidgetHost::new();
    let notes: Vec<_> = [
        ("native", None),
        ("zero", Some(0)),
        ("same", Some(24)),
        ("custom", Some(9)),
    ]
    .into_iter()
    .map(|(id, radius)| {
        let mut node = canvas_note::node_value(
            id,
            &format!("{id}-body"),
            json!("Review"),
            canvas_note::DEFAULT_COLOR,
        );
        if let Some(radius) = radius {
            node["cornerRadius"] = json!(radius);
        }
        node
    })
    .collect();
    seed(
        &mut host,
        &json!({"version":"1.2","children":notes}).to_string(),
    );
    host.editor_state.editor_ui.home.hide();
    host.editor_state.editor_ui.workspace.enter_professional();
    host.editor_state.set_single_selection(NodeId::new("same"));
    let radius_point = point_for_focus(&host, PropertyFocus::PositionR);
    for (id, expected, editable) in [
        ("native", 0., false),
        ("zero", 0., true),
        ("same", 24., true),
        ("custom", 9., true),
    ] {
        host.editor_state.set_single_selection(NodeId::new(id));
        let panel = PropertyPanel::for_selection(&host.editor_state).unwrap();
        assert_eq!(panel.snapshot.corner_radius, expected);
        assert_eq!(
            panel.hit_test(property_rect(&host), radius_point),
            editable.then_some(PropertyFocus::PositionR),
            "{id}"
        );
    }
}
