use super::*;
use op_editor_core::{EditorState, Locale, NodeId};
use serde_json::{json, Value};

const SIZE: (f32, f32) = (1100.0, 760.0);

fn fixture() -> WidgetHostNative {
    let mut doc: Value = serde_json::from_str(include_str!(
        "../../../../docs/testing/r141-prototype-canvas-reference/two-screen.op"
    ))
    .unwrap();
    doc["pages"][0]["children"][0]["screen"] = json!("/");
    doc["pages"][1]["children"][0]["screen"] = json!("/b");
    let mut host = WidgetHostNative::new();
    let mut state = EditorState::from_document(serde_json::from_value(doc).unwrap());
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.locale = Locale::EnUs;
    state.viewport.pan_x = 388.0;
    state.viewport.pan_y = 140.0;
    state.set_single_selection(NodeId::new("r141-go-b"));
    *host.editor_state_mut() = state;
    host.mark_paint_dirty_for_test();
    let _ = host.accessibility_tree_update(SIZE.0, SIZE.1);
    host
}

fn target(host: &mut WidgetHostNative, label: &str) -> Option<Point2D> {
    host.accessibility_tree_update(SIZE.0, SIZE.1)
        .nodes
        .iter()
        .find_map(|(_, node)| {
            if node.label()? != label {
                return None;
            }
            let b = node.bounds()?;
            Some(Point2D::new(
                ((b.x0 + b.x1) * 0.5) as f32,
                ((b.y0 + b.y1) * 0.5) as f32,
            ))
        })
}

fn begin(host: &mut WidgetHostNative, grip: &str) -> Point2D {
    let handle = target(host, grip).unwrap();
    assert_eq!(
        host.cursor_hint(handle.x, handle.y, SIZE.0, SIZE.1),
        jian_core::CursorHint::Grab
    );
    assert!(host.apply_press(handle.x, handle.y, SIZE.0, SIZE.1));
    assert!(host.prototype_link_captured());
    assert!(!host.is_dragging_node());
    target(host, "Drop target · Page B / B · /b").unwrap()
}

#[test]
fn native_link_owns_press_motion_escape_and_release_without_node_drag() {
    let mut host = fixture();
    let before = host.editor_state().doc.clone();
    let grip = "Drag prototype link · On tap";
    let destination = begin(&mut host, grip);
    assert!(!host.apply_pan_press(destination.x, destination.y));
    assert!(host.apply_cursor_move(destination.x, destination.y));
    assert!(host.apply_escape());
    assert!(
        host.apply_escape(),
        "a repeated Escape cannot clear selection mid-hold"
    );
    assert!(target(&mut host, "Drop target · Page B / B · /b").is_none());
    host.apply_cursor_move(destination.x + 8.0, destination.y);
    assert!(host.apply_release_with_viewport(SIZE.0, SIZE.1));
    assert_eq!(host.editor_state().doc, before);

    let destination = begin(&mut host, grip);
    host.apply_cursor_move(destination.x, destination.y);
    host.apply_cursor_move(-4.0, destination.y);
    assert!(host.apply_release_with_viewport(SIZE.0, SIZE.1));
    assert_eq!(host.editor_state().doc, before);
    assert!(!host.editor_state().history.can_undo());

    let destination = begin(&mut host, grip);
    assert!(host.apply_cursor_move(destination.x, destination.y));
    assert!(host.lose_prototype_link_capture());
    host.apply_release_with_viewport(SIZE.0, SIZE.1);
    assert_eq!(host.editor_state().doc, before);
    assert_eq!(host.editor_state().selection.anchor.as_str(), "r141-go-b");

    let destination = begin(&mut host, grip);
    assert!(host.apply_cursor_move(destination.x, destination.y));
    assert!(host.apply_release_with_viewport(SIZE.0, SIZE.1));
    assert!(!host.prototype_link_captured());
    assert_eq!(host.editor_state().history.past.len(), 1);
    assert!(target(&mut host, "Linked screen · Page B / B · /b").is_some());
    let destination = begin(&mut host, "Retarget prototype link · On tap");
    host.apply_cursor_move(destination.x, destination.y);
    assert!(host.apply_release_with_viewport(SIZE.0, SIZE.1));
    assert_eq!(host.editor_state().history.past.len(), 1);
    assert!(host.editor_state_mut().undo());
    host.mark_paint_dirty_for_test();
    assert_eq!(host.editor_state().doc, before);
    assert!(target(&mut host, "Linked screen · Page B / B · /b").is_none());
    assert!(host.editor_state_mut().redo());
    host.mark_paint_dirty_for_test();
    assert!(target(&mut host, "Linked screen · Page B / B · /b").is_some());
}
