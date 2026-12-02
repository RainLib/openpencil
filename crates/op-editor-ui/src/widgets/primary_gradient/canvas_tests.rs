use super::*;
use op_editor_core::{pen_node_ext::PenNodeExt, walkers::find_node_mut, NodeId};
use op_pen_loader::editor_state_to_active_page_layout_scene as scene;

pub(super) const SIZE: (f32, f32) = (1100.0, 760.0);
const START_GRIP: Point2D = Point2D::new(520.0, 309.0);
const MID_INSIDE: Point2D = Point2D::new(554.0, 288.0);

pub(super) fn fixture() -> (EditorState, LayoutScene) {
    let doc = jian_ops_schema::load_str(include_str!(
        "../../../../../docs/testing/r122-svg-import-reference/editable.op"
    ))
    .unwrap()
    .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.visible = false;
    state.editor_ui.sidebar_open = false;
    state.tool = Tool::Select;
    state.set_single_selection(NodeId::new("n7"));
    state.sync_inspector_viewport(SIZE.0);
    let layout = scene(&state);
    let bounds = layout.active_page().unwrap().find("n7").unwrap().bounds;
    assert_eq!(bounds.size, Point2D::new(68.0, 22.0));
    let page = canvas::canvas_rect(&state, SIZE.0, SIZE.1);
    state.viewport.zoom = 1.0;
    state.viewport.pan_x = 520.0 - bounds.origin.x - page.origin.x;
    state.viewport.pan_y = 280.0 - bounds.origin.y - page.origin.y;
    (state, layout)
}

#[test]
fn canvas_stop_guide_uses_physical_linear_projection_on_a_non_square_path() {
    let ramp = Ramp::from_bounds(Rect::xywh(3.0, 5.0, 68.0, 22.0), 135.0).unwrap();
    assert!((ramp.start - Point2D::new(12.9584, 8.2218)).length() < 0.0002);
    assert!((ramp.end - Point2D::new(61.0416, 23.7782)).length() < 0.0002);
    let css = ramp.project(Point2D::new(28.0, 42.0), 1.75);
    let t = 0.38125;
    assert!((css.fraction(css.grip(t)) - t).abs() < 0.000001);
    assert!((css.grip(t).distance(css.anchor(t)) - CONNECTOR).abs() < 0.00001);
    assert_eq!(css.anchor(4.0), css.end);
}

#[test]
fn placed_stop_guide_uses_authored_anchors_but_samples_the_shader_line() {
    use jian_ops_schema::style::LinearBoxGeometry;

    let bounds = Rect::xywh(22.0, 98.0, 68.0, 22.0);
    let geometry = LinearBoxGeometry {
        center: [0.375, -0.3409090909090909],
        length: 1.4238595552433715,
    };
    let ramp = Ramp::from_box(
        bounds,
        LinearBoxGradient {
            angle_deg: 118.61045966596521,
            geometry,
        },
    )
    .unwrap();
    assert_eq!(ramp.start, Point2D::new(5.0, 83.0));
    assert_eq!(ramp.end, Point2D::new(90.0, 98.0));
    assert!((ramp.fraction(ramp.anchor(0.38125)) - 0.38125).abs() < 1e-6);
    let sample = bounds.origin + Point2D::new(30.25, 17.25);
    let t = ramp.fraction(sample);
    let physical = Ramp::with_projection(ramp.start, ramp.end, [ramp.start, ramp.end]).unwrap();
    assert!((8.0 + (217.0 - 8.0) * t).round() == 201.0);
    assert!((t - physical.fraction(sample)).abs() > 0.25);
}

#[test]
fn the_placed_top_edge_guide_does_not_insert_but_the_painted_interior_does() {
    use jian_ops_schema::style::{LinearBoxGeometry, PenFill};
    use op_editor_core::fills::node_fills_mut;

    let (mut state, _) = fixture();
    let target = state.selection.anchor.clone();
    let node = find_node_mut(state.active_children_mut(), &target).unwrap();
    let PenFill::LinearGradient(body) = &mut node_fills_mut(node).unwrap()[0] else {
        panic!("fixture gradient");
    };
    body.box_geometry = Some(LinearBoxGeometry {
        center: [0.5, 0.0],
        length: 1.0,
    });
    let layout = scene(&state);
    assert!(model::open(&mut state));
    assert!(hit(&state, &layout, SIZE, Point2D::new(554.0, 280.0), 20).is_none());
    assert_eq!(
        hit(&state, &layout, SIZE, Point2D::new(520.0, 298.0), 20)
            .unwrap()
            .0,
        Hit::Grip(0)
    );
    assert_eq!(
        hit(&state, &layout, SIZE, MID_INSIDE, 20).unwrap().0,
        Hit::Insert(0.5)
    );
}

#[test]
fn canvas_stop_hit_preview_move_and_escape_are_owned_by_the_real_path() {
    let (mut state, layout) = fixture();
    let original = state.doc.clone();
    assert!(Overlay::from_editor(&state, &layout).is_none());
    assert!(model::open(&mut state));
    let overlay = Overlay::from_editor(&state, &layout).unwrap();
    assert_eq!(overlay.stops[0], (0.0, Color::rgb_u8(8, 187, 104)));
    assert_eq!(overlay.stops[1], (1.0, Color::rgb_u8(217, 43, 252)));
    assert_eq!(
        hit(&state, &layout, SIZE, START_GRIP, 20).unwrap().0,
        Hit::Grip(0)
    );
    assert!(hit(&state, &layout, SIZE, Point2D::new(532.0, 309.0), 20).is_none());
    assert!(hit(&state, &layout, SIZE, Point2D::new(554.0, 280.0), 20).is_none());
    // Move reserves small selection interiors for the current edit, not
    // the invisible resize strip previously covering this painted area.
    assert_eq!(
        hit(&state, &layout, SIZE, Point2D::new(554.0, 282.0), 20)
            .unwrap()
            .0,
        Hit::Insert(0.5)
    );
    hover(&mut state, &layout, SIZE, MID_INSIDE, 21);
    assert_eq!(
        Overlay::from_editor(&state, &layout).unwrap().preview,
        Some((0.5, Color::rgb_u8(113, 115, 178)))
    );
    assert_eq!(state.doc, original);
    assert!(press(&mut state, &layout, SIZE, START_GRIP, 22, true));
    assert!(drag(
        &mut state,
        &layout,
        START_GRIP + Point2D::new(13.25, 5.0),
        23
    ));
    let result = model::stops(&state).unwrap()[0].offset;
    assert!((result - 13.25 / 68.0).abs() < 0.000001);
    assert!(state.history.past.is_empty());
    assert!(super::super::escape(&mut state));
    assert_eq!(state.doc, original);
    assert_eq!(state.selection.anchor.as_str(), "n7");
    assert!(model::session(&state).is_some());
    assert!(!model::finish_drag(&mut state));
}

#[test]
fn canvas_stop_insert_release_and_loss_of_the_surface() {
    let (mut state, layout) = fixture();
    let original = state.doc.clone();
    assert!(model::open(&mut state));
    assert!(press(&mut state, &layout, SIZE, MID_INSIDE, 1, false));
    // The next RAF is not required for a completed gesture to be valid.
    assert!(can_finish(&state, &layout, 2));
    assert!(drag(
        &mut state,
        &layout,
        MID_INSIDE + Point2D::new(13.0, 6.0),
        3
    ));
    assert!(model::finish_drag(&mut state));
    let inserted = &model::stops(&state).unwrap()[1];
    assert_eq!(inserted.color, "#7173b2");
    assert!((inserted.offset - 47.0 / 68.0).abs() < 0.000001);
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert!(!state.undo());

    assert!(press(&mut state, &layout, SIZE, MID_INSIDE, 5, false));
    state.editor_ui.open_goodies(6);
    assert!(!can_finish(&state, &layout, 6));
    assert!(drag(&mut state, &layout, MID_INSIDE, 6));
    assert_eq!(state.doc, original);
    assert!(!press(&mut state, &layout, SIZE, MID_INSIDE, 7, false));
    state.editor_ui.close_scene_template_center();

    state.ui.gradient_inspector.as_mut().unwrap().nested_stop = Some(0);
    assert!(!press(&mut state, &layout, SIZE, MID_INSIDE, 8, false));
    assert!(super::super::escape(&mut state));
    assert!(press(&mut state, &layout, SIZE, MID_INSIDE, 9, false));
    state.toggle_inspector_disclosure(SIZE.0);
    assert!(super::super::sync(&mut state));
    assert!(Overlay::from_editor(&state, &layout).is_none());
    assert!(state.editor_ui.property_panel_collapsed);
    assert_eq!(state.selection.anchor.as_str(), "n7");
    assert_eq!(state.doc, original);
    assert!(state.history.past.is_empty());
}

#[test]
fn fractional_canvas_hit_samples_the_paint_without_rebasing_held_travel() {
    let (mut state, layout) = fixture();
    state.viewport.pan_x += 0.5;
    assert!(model::open(&mut state));
    let actual = Point2D::new(554.5, 288.0);
    let legacy = Point2D::new(555.0, 288.0);
    hover(&mut state, &layout, SIZE, actual, 20);
    assert_eq!(model::session(&state).unwrap().canvas_hover, Some(0.5));
    assert!(press_with_anchor(
        &mut state,
        &layout,
        SIZE,
        (actual, legacy),
        21,
        false
    ));
    assert_eq!(model::stops(&state).unwrap()[1].offset, 0.5);
    assert_eq!(model::stops(&state).unwrap()[1].color, "#7173b2");
    assert!(drag(
        &mut state,
        &layout,
        legacy + Point2D::new(13.0, 0.0),
        22
    ));
    assert!(model::finish_drag(&mut state));
    assert!((model::stops(&state).unwrap()[1].offset - 47.0 / 68.0).abs() < 1e-6);
}

#[test]
fn canvas_stops_decline_unpainted_geometry_and_ineligible_path_ancestors() {
    let (mut state, _) = fixture();
    let id = NodeId::new("n7");
    let PenNode::Path(path) = find_node_mut(state.active_children_mut(), &id).unwrap() else {
        panic!("fixture must be an SVG Path");
    };
    path.d = Some("M 0 0 L 68 0 L 0 22 Z".into());
    assert!(model::open(&mut state));
    let layout = scene(&state);
    assert!(Overlay::from_editor(&state, &layout).is_some());
    // A point in the triangle and a point within its bounding box only.
    assert!(hit(&state, &layout, SIZE, Point2D::new(546.0, 288.0), 1).is_some());
    assert!(hit(&state, &layout, SIZE, Point2D::new(568.0, 293.0), 1).is_none());

    let changes: [fn(&mut PenNode); 3] = [
        |n: &mut PenNode| n.base_mut().rotation = Some(12.0),
        |n: &mut PenNode| n.base_mut().visible = Some(false),
        |n: &mut PenNode| n.base_mut().locked = Some(true),
    ];
    for change in changes {
        let (mut state, _) = fixture();
        assert!(model::open(&mut state));
        change(&mut state.active_children_mut()[0]);
        let layout = scene(&state);
        assert!(Overlay::from_editor(&state, &layout).is_none());
        assert!(!press(&mut state, &layout, SIZE, START_GRIP, 1, true));
        assert!(state.history.past.is_empty());
    }
}
