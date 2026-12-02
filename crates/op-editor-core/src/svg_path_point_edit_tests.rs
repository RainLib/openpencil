use super::*;

const RAINLIB: &str = include_str!("../tests/fixtures/rainlib_logo_path.d");

fn path_state(d: &str) -> EditorState {
    let source = serde_json::json!({
        "version": "1.0.0", "children": [{
            "type": "path", "id": "rainlib", "x": 25.0, "y": 40.0,
            "width": 53.0, "height": 62.0, "closed": true, "d": d,
            "fillRule": "evenodd", "fill": [{"type":"solid","color":"#373832"}],
            "stroke": {"thickness":2,"fill":[{"type":"solid","color":"#000000"}]}
        }]
    });
    let mut state = EditorState::from_document(
        jian_ops_schema::load_str(&source.to_string())
            .unwrap()
            .value,
    );
    state.set_single_selection(NodeId::new("rainlib"));
    state
}

fn path(state: &EditorState) -> &PathNode {
    let PenNode::Path(path) = state.selected_node().unwrap() else {
        panic!("expected Path")
    };
    path
}

#[test]
fn svg_path_point_edit_entry_is_transient_for_all_rainlib_contours() {
    let mut state = path_state(RAINLIB.trim());
    let original = state.doc.clone();
    let revision = state.document_revision();
    assert_eq!(crate::svg_path_outline(RAINLIB).unwrap().contours.len(), 5);
    assert!(state.begin_svg_path_point_edit());
    let edit = state.svg_path_point_edit().unwrap();
    assert_eq!(edit.anchors().len(), 73);
    assert_eq!(edit.selected_handles().count(), 0);
    assert!(state.finish_svg_path_point_edit());
    assert_eq!(state.selection.anchor.as_str(), "rainlib");
    assert_eq!(state.doc, original);
    assert_eq!(state.document_revision(), revision);
    assert!(state.history.past.is_empty());
    assert!(!state.is_dirty());
}

#[test]
fn svg_path_point_edit_drag_keeps_rainlib_compound_paint_and_round_trips() {
    let mut state = path_state(RAINLIB.trim());
    let original = path(&state).clone();
    let unchanged_shape = crate::svg_path_outline(original.d.as_deref().unwrap()).unwrap();
    assert!(state.begin_svg_path_point_edit());
    let rect = crate::own_bounds(state.selected_node().unwrap());
    let edit = state.svg_path_point_edit().unwrap();
    let start = edit.projection(rect).unwrap().point(edit.anchors()[1]);
    state
        .begin_svg_path_control_drag(
            SvgPathControl::Anchor(1),
            start,
            rect,
            DMat2::IDENTITY,
            DMat2::IDENTITY,
        )
        .unwrap();
    assert_eq!(
        state
            .svg_path_point_edit()
            .unwrap()
            .selected_handles()
            .count(),
        2
    );
    assert!(state.move_svg_path_control(start + DVec2::new(3.0, -6.0)));
    assert!(state.move_svg_path_control(start + DVec2::new(6.0, -9.0)));
    assert!(state.release_svg_path_control());
    assert_eq!(state.history.past.len(), 1);
    let edited = path(&state).clone();
    let data = edited.d.as_deref().unwrap();
    let new_shape = crate::svg_path_outline(data).unwrap();
    assert_ne!(new_shape.contours[0], unchanged_shape.contours[0]);
    assert_eq!(new_shape.contours[1..], unchanged_shape.contours[1..]);
    assert_eq!(edited.fill_rule, original.fill_rule);
    assert_eq!(edited.fill, original.fill);
    assert_eq!(edited.stroke, original.stroke);
    assert_eq!(edited.closed, original.closed);
    assert!(edited.anchors.is_none());
    let serialized = serde_json::to_string(&state.doc).unwrap();
    let reloaded = jian_ops_schema::load_str(&serialized).unwrap().value;
    let PenNode::Path(loaded) = &reloaded.children[0] else {
        panic!("expected reloaded Path")
    };
    assert_eq!(*loaded, edited);
    assert!(state.undo());
    assert_eq!(*path(&state), original);
    assert!(state.svg_path_point_edit().is_none());
    assert!(state.redo());
    assert_eq!(*path(&state), edited);
}

#[test]
fn svg_path_point_edit_degenerate_line_and_rotated_refit_keep_unchanged_points_fixed() {
    let mut state = path_state("M 10 5 H 20 H 30");
    assert!(state.begin_svg_path_point_edit());
    let original_rect = crate::own_bounds(state.selected_node().unwrap());
    let own = DMat2::from_diagonal(DVec2::new(-1.0, 1.0)) * DMat2::from_angle(0.4);
    let ancestor = DMat2::from_angle(0.3);
    let world = |rect: DocRect, local: DVec2| {
        let pivot = DVec2::new(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        ancestor * (pivot + own * (local - pivot))
    };
    let projected = |state: &EditorState, index| {
        let rect = crate::own_bounds(state.selected_node().unwrap());
        let edit = state.svg_path_point_edit().unwrap();
        world(
            rect,
            edit.projection(rect).unwrap().point(edit.anchors()[index]),
        )
    };
    let start = projected(&state, 0);
    let untouched = projected(&state, 2);
    let delta = DVec2::new(12.0, -14.0);
    state
        .begin_svg_path_control_drag(
            SvgPathControl::Anchor(0),
            start,
            original_rect,
            ancestor * own,
            own,
        )
        .unwrap();
    assert!(state.move_svg_path_control(start + delta));
    assert!(projected(&state, 0).distance(start + delta) < 1e-8);
    assert!(projected(&state, 2).distance(untouched) < 1e-8);
    assert!(state.move_svg_path_control(start));
    assert_eq!(path(&state).d.as_deref(), Some("M 10 5 H 20 H 30"));
    assert_eq!(
        crate::own_bounds(state.selected_node().unwrap()),
        original_rect
    );
    assert!(state.release_svg_path_control());
    assert!(state.history.past.is_empty());
}

#[test]
fn svg_path_point_edit_keeps_arc_endpoints_and_expands_only_shorthand_geometry() {
    let input = "m1 2 q2 3 5 4 t6 0 a5 6 13 0110 1 z M40 20 c3 -4 7 -4 10 0 s-7 4 -10 0 z";
    let mut geometry = Geometry::parse(input).unwrap();
    assert_eq!(
        geometry.anchors().len(),
        6,
        "explicit return to M joins the seam"
    );
    assert_eq!(geometry.handles(1).next().unwrap().1, DVec2::new(9.0, 7.0));
    assert_eq!(
        geometry.handles(4).count(),
        2,
        "both cubic seam handles are reachable"
    );
    let (handle, _) = geometry.handles(1).next().unwrap();
    geometry.move_control(handle, DVec2::new(3.0, -4.0));
    let data = geometry.path_data().unwrap();
    assert!(
        data.contains("Q 12 3 12 6"),
        "independent reflected control: {data}"
    );
    assert!(
        data.contains("A 5 6 13 0 1 22 7"),
        "native arc retained: {data}"
    );
    assert!(
        data.contains("C 53 24 43 24 40 20 Z"),
        "other contour kept: {data}"
    );
    geometry.move_control(SvgPathControl::Anchor(3), DVec2::X);
    let data = geometry.path_data().unwrap();
    let arc = crate::svg_path_data::svg_path_outline(&data).unwrap();
    assert_eq!(arc.contours.len(), 2);
    assert!(data.contains("A 5 6 13 0 1 23 7"));
    for invalid in ["M0 0", "M0 0 L1 $2", "M0 0 A2 3 0 2 1 4 5", "L1 1"] {
        assert!(Geometry::parse(invalid).is_none(), "{invalid}");
    }
}
