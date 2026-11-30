use super::*;
use op_editor_core::{EditorState, NodeId, Point2D};

#[test]
fn a_single_variant_source_keeps_position_inside_the_resolved_pen_wrapper() {
    let raw = include_str!("../../../docs/testing/r274-variant-canvas/source.op");
    let mut state = EditorState::from_document(jian_ops_schema::load_str(raw).unwrap().value);
    let source = NodeId::new("source");
    state.set_single_selection(source.clone());
    assert!(state.create_component_from_node_name(&source));
    let group = state.create_component_variant_set().unwrap();
    let scene = editor_state_to_layout_scene(&state);
    let wrapper = scene.active_page().unwrap().find(group.as_str()).unwrap();
    assert_eq!(wrapper.bounds.origin, Point2D::new(150.0, 265.0));
    assert_eq!(wrapper.bounds.size, Point2D::new(334.0, 112.0));
    assert_eq!(wrapper.corner_radius, 5.0);
    assert_eq!(wrapper.stroke.as_ref().unwrap().width, 1.0);
    assert_eq!(
        wrapper.children[0].bounds.origin,
        Point2D::new(170.0, 285.0)
    );
    assert_eq!(
        wrapper.children[1].bounds.origin,
        Point2D::new(327.0, 285.0)
    );
    let appended = state.append_component_variant().unwrap();
    let scene = editor_state_to_layout_scene(&state);
    let wrapper = scene.active_page().unwrap().find(group.as_str()).unwrap();
    assert_eq!(wrapper.bounds.size.x, 491.0);
    assert_eq!(wrapper.children[2].id, appended.as_str());
    assert_eq!(wrapper.children[2].bounds.origin.x, 484.0);
    assert_eq!(wrapper.children[2].children[0].bounds.origin.x, 496.0);
}
