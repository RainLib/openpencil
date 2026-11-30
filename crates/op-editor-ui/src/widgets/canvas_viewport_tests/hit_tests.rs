//! Input hit-test tests — selection grips, rotation targets and arc controls.
//!
//! Split out of `canvas_viewport_tests.rs` to keep every file under
//! the repository's 800-line cap. Shared fixtures (`RecordingBackend`,
//! scene builders, transform-replay helpers) stay in that spine.

use super::*;

/// `selection_handle_at_point` + `rotation_corner_at_point` are
/// gated to single-select — multi-select paints an outline-only
/// overlay, so the hit-test must return `None` to match.
#[test]
fn selection_overlay_hit_tests_gate_to_single_select() {
    let scene = sample_scene();
    let canvas_rect = Rect::xywh(0.0, 0.0, 800.0, 600.0);
    // Frame "n1" bounds = (40, 40, 320, 200); at zoom 1, pan 0 the
    // top-left handle sits at the canvas-rect-relative origin.
    let handle_point = Point2D::new(40.0, 40.0);

    // Multi-select → both hit-tests return None.
    let mut multi = sample_state();
    multi.selection.set = vec![
        op_editor_core::NodeId::new("n1"),
        op_editor_core::NodeId::new("n2"),
    ];
    multi.selection.anchor = op_editor_core::NodeId::new("n1");
    assert!(
        selection_handle_at_point(canvas_rect, &scene, &multi, handle_point).is_none(),
        "multi-select must not expose handle hit-tests"
    );
    assert!(
        rotation_corner_at_point(canvas_rect, &scene, &multi, handle_point).is_none(),
        "multi-select must not expose rotation hit-tests"
    );

    // Single-select → the top-left handle is interactive again.
    let mut single = sample_state();
    single.doc.children = vec![named_frame_node("n1", "Frame")];
    single.set_single_selection(op_editor_core::NodeId::new("n1"));
    assert_eq!(
        selection_handle_at_point(canvas_rect, &scene, &single, handle_point),
        Some(SelectionHandle::TopLeft),
    );
}

#[test]
fn rotation_corner_does_not_steal_the_body_or_resize_region() {
    let scene = sample_scene();
    let canvas_rect = Rect::xywh(0.0, 0.0, 800.0, 600.0);
    let mut single = sample_state();
    single.doc.children = vec![named_frame_node("n1", "Frame")];
    single.set_single_selection(op_editor_core::NodeId::new("n1"));
    let rot_point = Point2D::new(40.0 - 12.0, 40.0 - 12.0);
    assert_eq!(
        rotation_corner_at_point(canvas_rect, &scene, &single, rot_point),
        Some(SelectionHandle::TopLeft),
    );
    for point in [
        Point2D::new(47., 47.),
        Point2D::new(48., 48.),
        Point2D::new(34., 34.),
    ] {
        assert!(rotation_corner_at_point(canvas_rect, &scene, &single, point).is_none());
    }
}

#[test]
fn move_and_scale_share_hittable_sides_and_corner_precedence() {
    let mut state = EditorState::new();
    state.doc.children = vec![named_rect_node("box", "Shape")];
    state.set_single_selection(op_editor_core::NodeId::new("box"));
    let scene = op_pen_loader::editor_state_to_layout_scene(&state);
    let bounds = scene
        .active_page()
        .unwrap()
        .find("box")
        .unwrap()
        .aggregate_bounds();
    let canvas = Rect::xywh(0., 0., 800., 600.);
    let p = bounds.origin;
    for tool in [op_editor_core::Tool::Select, op_editor_core::Tool::Scale] {
        state.tool = tool;
        let hit = |x, y| selection_handle_at_point(canvas, &scene, &state, p + Point2D::new(x, y));
        assert_eq!(hit(-7., -7.), Some(SelectionHandle::TopLeft));
        assert_eq!(hit(18., -7.), Some(SelectionHandle::Top));
        assert_eq!(hit(18., -8.), None);
    }
}

#[test]
fn arc_handle_positions_places_three_handles() {
    use crate::widgets::canvas_viewport::{arc_handle_positions, ArcHandle};
    // 100×100 ellipse at origin → centre (50, 50), radii 50.
    let mut node = SceneNode::leaf("e1", NodeKind::Ellipse);
    node.bounds = Rect::xywh(0.0, 0.0, 100.0, 100.0);
    node.arc_start_angle = Some(0.0);
    node.arc_sweep_angle = Some(90.0);
    node.arc_inner_radius = Some(0.5);
    let handles = arc_handle_positions(&node).expect("ellipse yields handles");
    // Start handle at 0° → +X perimeter (100, 50).
    assert_eq!(handles[0].0, ArcHandle::Start);
    assert!((handles[0].1.x - 100.0).abs() < 0.01);
    assert!((handles[0].1.y - 50.0).abs() < 0.01);
    // Sweep handle at 90° → +Y perimeter (50, 100).
    assert_eq!(handles[1].0, ArcHandle::Sweep);
    assert!((handles[1].1.x - 50.0).abs() < 0.01);
    assert!((handles[1].1.y - 100.0).abs() < 0.01);
    // Inner handle at start angle, half radius → (75, 50).
    assert_eq!(handles[2].0, ArcHandle::Inner);
    assert!((handles[2].1.x - 75.0).abs() < 0.01);
}

#[test]
fn arc_handle_positions_none_for_non_ellipse() {
    let mut node = SceneNode::leaf("r1", NodeKind::Rect);
    node.bounds = Rect::xywh(0.0, 0.0, 100.0, 100.0);
    assert!(crate::widgets::canvas_viewport::arc_handle_positions(&node).is_none());
}
