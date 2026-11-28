use super::{seed, Point2D, WidgetHostNative};
use crate::widget_host::CursorHint;
use op_editor_core::{NodeId, PenNodeExt, Tool};
use serde_json::{json, Value};

const WIDE: (f32, f32) = (1298.0, 1029.0);
const NARROW: (f32, f32) = (820.0, 900.0);

fn host(mixed: bool, zoom: f32) -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    let other = if mixed {
        json!({"id":"b","type":"text","x":-65,"y":-52,"textGrowth":"auto",
            "content":"R107 auto","fontFamily":"Inter","fontSize":16})
    } else {
        json!({"id":"b","type":"rectangle","x":-65,"y":-52,"width":58,"height":40})
    };
    seed(
        &mut host,
        &json!({"version":"1.1","children":[
            {"id":"a","type":"rectangle","x":-196,"y":-132,"width":100,"height":60}, other
        ]})
        .to_string(),
    );
    let s = host.editor_state_mut();
    s.editor_ui.home.hide();
    s.editor_ui.sidebar_open = false;
    s.editor_ui.property_panel_collapsed = true;
    s.viewport.zoom = zoom;
    s.viewport.pan_x = 242.0 + 196.0 * zoom;
    s.viewport.pan_y = 286.0 + 132.0 * zoom;
    select_pair(&mut host);
    host.apply_set_tool(Tool::Select);
    host.layout_scene();
    host
}

fn select_pair(host: &mut WidgetHostNative) {
    host.editor_state_mut()
        .set_single_selection(NodeId::new("a"));
    host.editor_state_mut().toggle_selection(NodeId::new("b"));
}

fn screen(host: &WidgetHostNative, doc: Point2D, size: (f32, f32)) -> Point2D {
    let (left, top, _, _) = host.canvas_region(size.0, size.1);
    let v = &host.editor_state().viewport;
    Point2D::new(left + v.pan_x, top + v.pan_y) + doc * v.zoom
}

fn pose(host: &WidgetHostNative, id: &str) -> Value {
    serde_json::to_value(
        host.editor_state()
            .active_children()
            .iter()
            .find(|n| n.id_str() == id)
            .unwrap(),
    )
    .unwrap()
}

fn preview_pose_a(host: &WidgetHostNative) -> (f32, f32, f32, f32) {
    let (scene, _) = host
        .move_selection
        .as_ref()
        .unwrap()
        .preview(&host.editor_state, &host.scene_cache)
        .unwrap();
    let r = scene
        .active_page()
        .unwrap()
        .find("a")
        .unwrap()
        .aggregate_bounds();
    (r.origin.x, r.origin.y, r.size.x, r.size.y)
}

fn preview_a(host: &WidgetHostNative) -> (f32, f32) {
    let (_, _, w, h) = preview_pose_a(host);
    (w, h)
}

#[test]
fn move_group_corner_owns_the_pointer_and_live_shift_with_the_inspector_closed() {
    for (view, zoom) in [(NARROW, 1.0), (WIDE, 1.0), (WIDE, 2.0)] {
        let mut host = host(false, zoom);
        let before = host.editor_state().doc.clone();
        let at = screen(&host, Point2D::new(-7.0, -12.0), view);
        assert_eq!(
            host.cursor_hint(at.x + 7.0, at.y + 7.0, view.0, view.1),
            CursorHint::ResizeNwse
        );
        assert_eq!(
            host.cursor_hint(at.x + 8.0, at.y + 8.0, view.0, view.1),
            CursorHint::Default
        );
        assert!(host.apply_press(at.x, at.y, view.0, view.1));
        assert!(host.move_selection.is_some());
        assert!(host.apply_cursor_move(at.x + 60.0 * zoom, at.y + 26.0 * zoom));
        assert_eq!(preview_a(&host), (132.0, 73.0));
        assert_eq!(host.editor_state().doc, before);
        assert!(!host.editor_state().history.can_undo());
        host.set_modifier_shift(true);
        assert_eq!(preview_a(&host), (132.0, 79.0));
        assert!(host.apply_release_with_viewport(view.0, view.1));
        assert_eq!(pose(&host, "a")["height"], json!(79.0));
        assert_eq!(host.editor_state().selection_count(), 2);
        assert!(host.editor_state_mut().undo());
        assert_eq!(host.editor_state().doc, before);
        assert!(!host.editor_state().history.can_undo());
    }
}

#[test]
fn move_blank_tap_slop_and_shift_translation_do_not_arm_a_marquee() {
    let mut host = host(false, 1.0);
    let before = host.editor_state().doc.clone();
    let p = screen(&host, Point2D::new(-84.0, -66.0), NARROW);
    for (shift, delta, selected, dx) in [
        (false, [0.0, 0.0], 0, 0.0),
        (true, [0.0, 0.0], 2, 0.0),
        (false, [4.0, 0.0], 0, 0.0),
        (false, [3.0, 3.0], 2, 0.0),
        (true, [5.0, 0.0], 2, 5.0),
        (true, [36.0, 26.0], 2, 36.0),
    ] {
        select_pair(&mut host);
        host.set_modifier_shift(shift);
        assert!(host.apply_press(p.x, p.y, NARROW.0, NARROW.1));
        assert_eq!(host.editor_state().selection_count(), 2);
        assert!(host.apply_cursor_move(p.x + delta[0], p.y + delta[1]));
        assert!(host.marquee_drag.is_none());
        assert_eq!(host.editor_state().doc, before);
        assert!(host.apply_release_with_viewport(NARROW.0, NARROW.1));
        assert_eq!(host.editor_state().selection_count(), selected);
        assert_eq!(pose(&host, "a")["x"], json!(-196.0 + dx));
        assert_eq!(pose(&host, "b")["x"], json!(-65.0 + dx));
        if dx != 0.0 {
            assert_eq!(pose(&host, "a")["y"], json!(-132.0 + delta[1]));
            assert!(host.editor_state_mut().undo());
        }
        assert_eq!(host.editor_state().doc, before);
        assert!(!host.editor_state().history.can_undo());
    }
}

#[test]
fn move_held_escape_follows_translation_and_freezes_resize_until_release() {
    for view in [NARROW, WIDE] {
        for resize in [false, true] {
            let mut host = host(false, 1.0);
            let (point, first_pose, final_pose) = if resize {
                (
                    (-7.0, -12.0),
                    (-196.0, -132.0, 119.0, 71.0),
                    (-196.0, -132.0, 119.0, 71.0),
                )
            } else {
                (
                    (-84.0, -66.0),
                    (-161.0, -110.0, 100.0, 60.0),
                    (-136.0, -90.0, 100.0, 60.0),
                )
            };
            let before = host.editor_state().doc.clone();
            let revision = host.editor_state().document_revision();
            let start = screen(&host, Point2D::new(point.0, point.1), view);
            assert!(host.apply_press(start.x, start.y, view.0, view.1));
            assert!(host.apply_cursor_move(start.x + 35.0, start.y + 22.0));
            assert_eq!(preview_pose_a(&host), first_pose);
            assert_eq!(host.editor_state().selection_count(), 2);
            assert!(host.apply_escape());
            assert_eq!(host.editor_state().selection_count(), 0);
            assert_eq!(host.has_escaped_move_resize(), resize);
            assert_eq!(preview_pose_a(&host), first_pose);
            assert!(host.apply_cursor_move(start.x + 60.0, start.y + 42.0));
            host.set_modifier_shift(true);
            assert_eq!(preview_pose_a(&host), final_pose);
            assert_eq!(host.editor_state().doc, before);
            assert_eq!(host.editor_state().document_revision(), revision);
            assert!(!host.editor_state().is_dirty());
            assert!(!host.editor_state().history.can_undo());
            assert!(host.apply_release_with_viewport(view.0, view.1));
            assert!(!host.has_escaped_move_resize());
            let a = pose(&host, "a");
            assert_eq!(
                [&a["x"], &a["y"], &a["width"], &a["height"]],
                [
                    &json!(final_pose.0),
                    &json!(final_pose.1),
                    &json!(final_pose.2),
                    &json!(final_pose.3)
                ]
            );
            assert_eq!(host.editor_state().selection_count(), 0);
            assert!(host.editor_state().is_dirty());
            assert!(host.editor_state_mut().undo());
            assert_eq!(host.editor_state().doc, before);
            assert_eq!(host.editor_state().selection_count(), 0);
            assert!(!host.editor_state().is_dirty());
            assert!(!host.editor_state().history.can_undo());
        }
    }
}

#[test]
fn move_pressed_escape_and_a_translation_returned_to_origin_make_no_history() {
    for (point, delta, after) in [
        ((-84.0, -66.0), (0.0, 0.0), (60.0, 42.0)),
        ((-84.0, -66.0), (3.0, 3.0), (60.0, 42.0)),
        ((-84.0, -66.0), (35.0, 22.0), (0.0, 0.0)),
        ((-7.0, -12.0), (0.0, 0.0), (60.0, 42.0)),
    ] {
        let mut host = host(false, 1.0);
        let before = host.editor_state().doc.clone();
        let p = screen(&host, Point2D::new(point.0, point.1), NARROW);
        assert!(host.apply_press(p.x, p.y, NARROW.0, NARROW.1));
        assert!(host.apply_cursor_move(p.x + delta.0, p.y + delta.1));
        assert!(host.apply_escape());
        assert!(host.apply_cursor_move(p.x + after.0, p.y + after.1));
        assert!(host.apply_release_with_viewport(NARROW.0, NARROW.1));
        assert!(host.move_selection.is_none());
        assert_eq!(host.editor_state().selection_count(), 0);
        assert_eq!(host.editor_state().doc, before);
        assert!(!host.editor_state().history.can_undo());
        assert!(!host.editor_state().is_dirty());
    }
}

#[test]
fn move_genuine_pointer_cancellation_removes_the_draft_even_after_escape() {
    for point in [(-84.0, -66.0), (-7.0, -12.0)] {
        for escape in [false, true] {
            let mut host = host(false, 1.0);
            let before = host.editor_state().doc.clone();
            let start = screen(&host, Point2D::new(point.0, point.1), NARROW);
            assert!(host.apply_press(start.x, start.y, NARROW.0, NARROW.1));
            assert!(host.apply_cursor_move(start.x + 35.0, start.y + 22.0));
            if escape {
                assert!(host.apply_escape());
            }
            assert!(host.cancel_native_touch_gestures());
            assert!(host.move_selection.is_none());
            host.apply_release_with_viewport(NARROW.0, NARROW.1);
            assert_eq!(
                host.editor_state().selection_count(),
                if escape { 0 } else { 2 }
            );
            assert_eq!(host.editor_state().doc, before);
            assert!(!host.editor_state().history.can_undo());
        }
    }
}

#[test]
fn without_move_capture_escape_keeps_scale_and_composer_keyboard_routing() {
    let mut host = host(false, 1.0);
    let before = host.editor_state().doc.clone();
    host.apply_set_tool(Tool::Scale);
    let start = screen(&host, Point2D::new(-7.0, -12.0), NARROW);
    assert!(host.apply_press(start.x, start.y, NARROW.0, NARROW.1));
    assert!(host.apply_cursor_move(start.x + 35.0, start.y + 22.0));
    assert!(host.scale_gesture.is_some());
    assert!(host.move_selection.is_none());
    assert!(host.apply_escape());
    assert!(host.scale_gesture.is_none());
    host.apply_release_with_viewport(NARROW.0, NARROW.1);
    assert_eq!(host.editor_state().tool, Tool::Scale);
    assert_eq!(host.editor_state().selection_count(), 2);
    assert_eq!(host.editor_state().doc, before);
    assert!(!host.editor_state().history.can_undo());

    host.apply_set_tool(Tool::Select);
    host.editor_state_mut().sync_chat_draft_layers(0);
    host.editor_state_mut().chat.focus_input_at_end(0);
    assert!(host.apply_escape());
    assert!(!host.editor_state().chat.focused);
    assert_eq!(host.editor_state().selection_count(), 2);
    assert!(host.apply_escape());
    assert_eq!(host.editor_state().selection_count(), 0);
    assert_eq!(host.editor_state().doc, before);
}

#[test]
fn move_right_edge_uses_resolved_intrinsic_width_and_preserves_text_font() {
    let mut host = host(true, 1.0);
    let before = host.editor_state().doc.clone();
    let text = host
        .layout_scene()
        .active_page()
        .unwrap()
        .find("b")
        .unwrap()
        .aggregate_bounds();
    let right = text.origin.x + text.size.x;
    let middle = (-132.0 + text.origin.y + text.size.y) * 0.5;
    let p = screen(&host, Point2D::new(right, middle), WIDE);
    let w = f64::from(text.size.x);
    let expected_width = (w * (1.0 + 42.0 / (131.0 + w))).round();
    assert_eq!(
        host.cursor_hint(p.x, p.y - 1.0, WIDE.0, WIDE.1),
        CursorHint::ResizeEw
    );
    assert!(host.apply_press(p.x, p.y, WIDE.0, WIDE.1));
    assert!(host.apply_cursor_move(p.x + 42.0, p.y + 11.0));
    assert_eq!(host.editor_state().doc, before);
    assert!(host.apply_release_with_viewport(WIDE.0, WIDE.1));
    let node = pose(&host, "b");
    assert_eq!(node["width"], json!(expected_width));
    assert_eq!(node["y"], json!(-52.0));
    assert_eq!(node["textGrowth"], json!("fixed-width"));
    assert_eq!(node["fontSize"], json!(16.0));
    assert!(node.get("height").is_none());
    let reopened =
        jian_ops_schema::load_str(&serde_json::to_string(&host.editor_state().doc).unwrap())
            .unwrap()
            .value;
    assert_eq!(reopened, host.editor_state().doc);
    assert!(host.editor_state_mut().undo());
    assert_eq!(host.editor_state().doc, before);
}

#[test]
fn comment_mode_keeps_its_real_canvas_press_over_a_move_corner() {
    let mut host = host(false, 1.0);
    host.editor_state_mut().editor_ui.comments.mode = true;
    let p = screen(&host, Point2D::new(-7.0, -12.0), WIDE);
    assert!(host.apply_press(p.x, p.y, WIDE.0, WIDE.1));
    assert!(host.editor_state().editor_ui.comments.open.is_some());
    assert!(host.move_selection.is_none());
}
