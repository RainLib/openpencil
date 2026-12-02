//! Shared production-scene gesture policy, including exact CSS boundaries.

use super::canvas_snapping::{move_delta, resize, CanvasSnap};
use super::SelectionHandle;
use crate::Rect;
use op_editor_core::{EditorState, NodeId, PenNodeExt};

fn fixture(reference: &str, width: f64, height: f64) -> EditorState {
    let doc = format!(
        r#"{{"version":"1.0.0","children":[
          {{"type":"rectangle","id":"moving","x":148.11,"y":27.68,"width":{width},"height":{height}}},
          {reference}
        ]}}"#
    );
    let mut state = EditorState::from_document(jian_ops_schema::load_str(&doc).unwrap().value);
    state.editor_ui.home.hide();
    state.viewport.zoom = 1.0;
    state.set_single_selection(NodeId::new("moving"));
    state
}

fn capture(state: &EditorState) -> CanvasSnap {
    CanvasSnap::capture(
        state,
        &op_pen_loader::editor_state_to_active_page_layout_scene(state),
    )
    .expect("a free root Rectangle has a resolved snap basis")
}

#[test]
fn root_drag_uses_pointer_steps_after_a_free_frame_accepts_it() {
    use op_editor_core::drag_mutators::DragDropTarget;
    let mut state = fixture(
        r#"{"type":"frame","id":"receiver","x":100,"y":120,"width":300,"height":300,"layout":"none","children":[]}"#,
        30.,
        47.,
    );
    let basis = capture(&state);
    assert!(state.move_node_to_drop_target(
        &NodeId::new("moving"),
        DragDropTarget::Container {
            parent_id: NodeId::new("receiver"),
            parent_abs_x: 100.,
            parent_abs_y: 120.,
            index: 0
        },
        155.,
        151.,
        30.,
        47.,
    ));
    assert_eq!(
        move_delta(&mut state, Some(&basis), (9., 127.), (2., 3.)),
        (2., 3.)
    );
}

fn origin(state: &EditorState) -> (f64, f64) {
    let base = state.selected_node().unwrap().base();
    (base.x.unwrap(), base.y.unwrap())
}

fn travel(state: &mut EditorState, basis: &CanvasSnap, x: f64, y: f64) {
    let delta = move_delta(state, Some(basis), (x, y), (0.0, 0.0));
    state.translate_selected(delta.0, delta.1);
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.0001, "{a} is not {b}");
}

const REFERENCE: &str =
    r#"{"type":"rectangle","id":"other","x":65,"y":-82,"width":74,"height":47}"#;

#[test]
fn object_window_releases_on_unsnapped_total_travel_at_five_css_pixels() {
    let mut state = fixture(REFERENCE, 30.0, 47.0);
    state.editor_ui.agent_settings.snap_to_pixel_grid = false;
    let basis = capture(&state);
    for distance in [-5.0, -4.75, -4.5, 0.0, 4.75, 5.0, 5.25] {
        // A single gesture moves through the target and out the other side.
        travel(&mut state, &basis, 0.0, -82.0 - 27.68 + distance);
        let inside = distance.abs() < 5.0;
        close(
            origin(&state).1,
            if inside { -82.0 } else { -82.0 + distance },
        );
        assert_eq!(
            state.editor_ui.active_guides.iter().any(|g| !g.vertical),
            inside
        );
    }
    state.editor_ui.agent_settings.snap_to_objects = false;
    travel(&mut state, &basis, 0.0, -82.0 - 27.68 + 2.0);
    close(origin(&state).1, -80.0);
    assert!(state.editor_ui.active_guides.is_empty());
}

#[test]
fn pixel_snap_rounds_only_move_position_or_resized_size_and_ignores_grid_visibility() {
    for grid in [false, true] {
        for pixel in [false, true] {
            let mut state = fixture(REFERENCE, 30.25, 47.25);
            let prefs = &mut state.editor_ui.agent_settings;
            prefs.show_pixel_grid = grid;
            prefs.snap_to_pixel_grid = pixel;
            prefs.snap_to_objects = false;
            let basis = capture(&state);
            travel(&mut state, &basis, 13.0, 7.0);
            let (x, y) = origin(&state);
            close(x, if pixel { 161.0 } else { 161.11 });
            close(y, if pixel { 35.0 } else { 34.68 });
            let node = state.selected_node().unwrap();
            assert_eq!(
                (node.width_px(), node.height_px()),
                (Some(30.25), Some(47.25))
            );
            state.active_children_mut()[0].base_mut().x = Some(148.11);
            state.active_children_mut()[0].base_mut().y = Some(27.68);
            let _ = resize(
                &mut state,
                Some(&basis),
                Rect::xywh(148.11, 27.68, 30.25, 47.25),
                SelectionHandle::BottomRight,
                (11.0, 8.0),
                (Some(148.11), Some(27.68)),
            );
            assert_eq!(origin(&state), (148.11, 27.68));
            let node = state.selected_node().unwrap();
            assert_eq!(node.width_px(), Some(if pixel { 41.0 } else { 41.25 }));
            assert_eq!(node.height_px(), Some(if pixel { 55.0 } else { 55.25 }));
        }
    }
}

#[test]
fn locked_hidden_and_rotated_layers_are_not_object_snap_targets() {
    for extra in [r#""locked":true"#, r#""visible":false"#, r#""rotation":15"#] {
        let reference = format!(
            r#"{{"type":"rectangle","id":"other","x":65,"y":-82,"width":74,"height":47,{extra}}}"#
        );
        let mut state = fixture(&reference, 30.0, 47.0);
        state.editor_ui.agent_settings.snap_to_pixel_grid = false;
        let basis = capture(&state);
        travel(&mut state, &basis, 0.0, -110.0);
        close(origin(&state).1, -82.32);
        assert!(state.editor_ui.active_guides.is_empty(), "{extra}");
    }
}

#[test]
fn combined_snaps_keep_integer_geometry_while_approaching_a_fractional_guide() {
    let reference = r#"{"type":"rectangle","id":"other","x":65,"y":80.93,"width":74,"height":47}"#;
    let mut state = fixture(reference, 30.0, 47.0);
    let basis = capture(&state);
    for (raw, expected, guide) in [
        (75.93, 80.0, true),
        (77.43, 80.0, true),
        (80.93, 81.0, true),
        (84.43, 81.0, true),
        (85.68, 86.0, false),
    ] {
        travel(&mut state, &basis, 0.0, raw - 27.68);
        assert_eq!(origin(&state), (148.0, expected));
        assert_eq!(
            state.editor_ui.active_guides.iter().any(|g| !g.vertical),
            guide
        );
    }
    state.active_children_mut()[0].base_mut().x = Some(148.11);
    state.active_children_mut()[0].base_mut().y = Some(27.68);
    for (pixel, height) in [(false, 53.25), (true, 53.0)] {
        state.editor_ui.agent_settings.snap_to_pixel_grid = pixel;
        resize(
            &mut state,
            Some(&basis),
            Rect::xywh(148.11, 27.68, 30.0, 47.0),
            SelectionHandle::BottomRight,
            (0.0, 4.0),
            (Some(148.11), Some(27.68)),
        );
        close(state.selected_node().unwrap().height_px().unwrap(), height);
        assert_eq!(origin(&state), (148.11, 27.68));
    }
}
