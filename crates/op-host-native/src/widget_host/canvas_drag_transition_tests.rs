use super::{NodeDragState, WidgetHostNative};
use op_editor_core::NodeId;
use op_editor_ui::Rect;

#[test]
fn starting_node_drag_cancels_prior_layout_transition() {
    let mut host = WidgetHostNative::new();
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0.0","children":[
          {"type":"rectangle","id":"moving","name":"Moving","x":100,"y":80,
           "width":120,"height":60}
        ]}"#,
    )
    .expect("fixture JSON parses")
    .value;
    *host.editor_state_mut() = op_editor_core::EditorState::from_document(doc);
    host.editor_state_mut()
        .set_single_selection(NodeId::new("moving"));
    host.mark_paint_dirty_for_test();
    let _ = host.layout_scene();

    host.set_now_ms(1_000);
    host.start_layout_transition_from_bounds(
        &NodeId::new("moving"),
        Rect::xywh(20.0, 80.0, 120.0, 60.0),
    );
    assert!(host.layout_transition.is_some());

    host.node_drag = Some(NodeDragState {
        last_screen_x: 500.0,
        last_screen_y: 500.0,
        press_screen_x: 500.0,
        press_screen_y: 500.0,
        moved: false,
        total_dx: 0.0,
        total_dy: 0.0,
        overlay_bounds: None,
    });
    assert!(host.apply_cursor_move(520.0, 500.0));

    assert!(host.layout_transition.is_none());
    let scene_x = host
        .layout_scene()
        .active_page()
        .and_then(|page| page.find("moving"))
        .expect("moving scene node")
        .bounds
        .origin
        .x;
    assert_eq!(scene_x, 120.0);
}

fn small_zoom_drag(doc: &str, id: &str, parent: Option<&str>) -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    let state =
        op_editor_core::EditorState::from_document(jian_ops_schema::load_str(doc).unwrap().value);
    host.install_imported_state(state);
    let state = host.editor_state_mut();
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.reduced_motion = true;
    state.viewport.zoom = 0.245;
    state.viewport.pan_x = 270.0;
    state.viewport.pan_y = 180.0;
    state.chat.collapsed = true;
    state.editor_ui.entered_container = parent.map(NodeId::new);
    state.set_single_selection(NodeId::new(id));
    host.apply_set_tool(op_editor_core::Tool::Select);
    host.set_now_ms(1_000);
    host.layout_scene();
    host
}

#[test]
fn dragging_a_preselected_import_wrapper_keeps_parent_and_descendants_together() {
    let doc = r##"{"version":"1.0.0","children":[
      {"type":"frame","id":"outer","name":"div","layout":"none","x":32.5,"y":62.25,"width":855,"height":536,
        "children":[{"type":"frame","id":"inner","name":"div","layout":"none","x":0,"y":0,"width":855,"height":536,
        "fill":[{"type":"solid","color":"#252528"}],"children":[
        {"type":"rectangle","id":"detail","x":100,"y":90,"width":50,"height":40,"fill":[{"type":"solid","color":"#abcdef"}]}]}]}]}"##;
    let mut host = small_zoom_drag(doc, "outer", None);
    let (left, top, _, _) = host.canvas_region(1180., 820.);
    let at = (left + 270. + 350. * 0.245, top + 180. + 250. * 0.245);
    let origin = |host: &mut WidgetHostNative, id| {
        host.layout_scene()
            .active_page()
            .unwrap()
            .find(id)
            .unwrap()
            .aggregate_bounds()
            .origin
    };
    let outer = origin(&mut host, "outer");
    let detail = origin(&mut host, "detail");
    host.apply_cursor_move(at.0, at.1);
    assert!(host.apply_press(at.0, at.1, 1180., 820.));
    for (dx, dy) in [(1.8, 29.7), (4.5, 74.25)] {
        assert!(host.apply_cursor_move(at.0 + dx, at.1 + dy));
        assert_eq!(host.editor_state().selection.anchor, NodeId::new("outer"));
        let moved = origin(&mut host, "outer") - outer;
        let child = origin(&mut host, "detail") - detail;
        assert!((moved.x * 0.245 - dx).abs() < 0.5 && (moved.y * 0.245 - dy).abs() < 0.5);
        assert!((moved.x - child.x).abs() < 0.01 && (moved.y - child.y).abs() < 0.01);
    }
    host.apply_release();
    let saved = serde_json::to_string(&host.editor_state().doc).unwrap();
    let mut reopened = small_zoom_drag(&saved, "outer", None);
    assert_eq!(origin(&mut reopened, "outer"), origin(&mut host, "outer"));
    assert_eq!(origin(&mut reopened, "detail"), origin(&mut host, "detail"));
}

#[test]
fn floating_flex_drag_follows_small_steps_after_its_slot_reorders() {
    let doc = r##"{"version":"1.0.0","children":[{"type":"frame","id":"flow","x":24,"y":24,"width":680,"height":900,"layout":"vertical","gap":14,
        "children":[{"type":"frame","id":"card","width":520,"height":280,"layout":"none","fill":[{"type":"solid","color":"#252528"}]},
        {"type":"rectangle","id":"sibling","width":200,"height":80,"fill":[{"type":"solid","color":"#614444"}]}]}]}"##;
    let mut host = small_zoom_drag(doc, "card", Some("flow"));
    let bounds = host
        .layout_scene()
        .active_page()
        .unwrap()
        .find("card")
        .unwrap()
        .bounds;
    let (left, top, _, _) = host.canvas_region(1180., 820.);
    let (x, y) = (
        left + 270. + (bounds.origin.x + 250.) * 0.245,
        top + 180. + (bounds.origin.y + 130.) * 0.245,
    );
    host.apply_cursor_move(x, y);
    assert!(host.apply_press(x, y, 1180., 820.));
    for offset in [29.7, 73.5, 74.25] {
        assert!(host.apply_cursor_move(x + 4.5, y + offset));
        let preview = host.node_drag.unwrap().overlay_bounds.unwrap();
        assert!(
            ((preview.origin.y - bounds.origin.y) * 0.245 - offset).abs() < 0.25,
            "held image must advance by the pointer step after reordering"
        );
    }
    host.apply_release();
    let json = serde_json::to_value(&host.editor_state().doc).unwrap();
    assert_eq!(json["children"][0]["children"][1]["id"], "card");
}
