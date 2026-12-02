use super::WidgetHost;
use op_editor_core::{own_bounds, walkers::find_node, NodeId, PenNodeExt, Tool};
use op_editor_ui::Point2D;

const VW: f32 = 1200.0;
const VH: f32 = 800.0;

fn seed(host: &mut WidgetHost) {
    let doc = jian_ops_schema::load_str(
        r##"{"version":"1.0.0","children":[
          {"type":"rectangle","id":"box","name":"Box","x":100,"y":100,"width":120,"height":80,
           "fill":[{"type":"solid","color":"#2563EB"}]}
        ]}"##,
    )
    .expect("fixture JSON parses")
    .value;
    host.editor_state = op_editor_core::EditorState::from_document(doc);
    host.editor_state.tool = Tool::Select;
    host.editor_state.viewport.pan_x = 400.0;
    host.editor_state.set_single_selection(NodeId::new("box"));
    host.editor_state_dirty = true;
}

fn seed_container(host: &mut WidgetHost) {
    let doc = jian_ops_schema::load_str(
        r##"{"version":"1.0.0","children":[
          {"type":"frame","id":"box","name":"Frame","x":100,"y":100,
           "width":120,"height":80,"layout":"none","children":[
             {"type":"rectangle","id":"child","name":"Child","x":10,"y":12,
              "width":30,"height":20,"fill":[{"type":"solid","color":"#22C55E"}]}
           ]}
        ]}"##,
    )
    .expect("container fixture JSON parses")
    .value;
    host.editor_state = op_editor_core::EditorState::from_document(doc);
    host.editor_state.tool = Tool::Select;
    host.editor_state.viewport.pan_x = 400.0;
    host.editor_state.set_single_selection(NodeId::new("box"));
    host.editor_state_dirty = true;
}

fn screen(host: &WidgetHost, doc_x: f32, doc_y: f32) -> Point2D {
    let (cx0, cy0, _, _) = host.canvas_region(VW, VH);
    Point2D::new(cx0 + host.editor_state.viewport.pan_x + doc_x, cy0 + doc_y)
}

fn box_bounds(host: &WidgetHost) -> op_editor_core::DocRect {
    let node = find_node(host.editor_state.active_children(), &NodeId::new("box"))
        .expect("box remains in document");
    own_bounds(node)
}

#[test]
fn select_tool_dragging_bottom_right_handle_resizes_selected_shape_like_native() {
    let mut host = WidgetHost::new();
    seed(&mut host);

    let press = screen(&host, 220.0, 180.0);
    let move_to = screen(&host, 260.0, 205.0);

    assert!(host.apply_press(press.x, press.y, VW, VH));
    assert!(host.apply_cursor_move(move_to.x, move_to.y));
    assert!(host.apply_release_with_viewport(VW, VH));

    let bounds = box_bounds(&host);
    assert_eq!(bounds.x, 100.0);
    assert_eq!(bounds.y, 100.0);
    assert_eq!(bounds.w, 160.0);
    assert_eq!(bounds.h, 105.0);
}

#[test]
fn dragging_container_handle_resizes_only_the_container() {
    let mut host = WidgetHost::new();
    seed_container(&mut host);

    let press = screen(&host, 220.0, 180.0);
    let move_to = screen(&host, 260.0, 205.0);

    assert!(host.apply_press(press.x, press.y, VW, VH));
    assert!(host.apply_cursor_move(move_to.x, move_to.y));
    assert!(host.apply_release_with_viewport(VW, VH));

    let bounds = box_bounds(&host);
    assert_eq!(bounds.w, 160.0);
    assert_eq!(bounds.h, 105.0);
    let child = find_node(host.editor_state.active_children(), &NodeId::new("child"))
        .expect("child remains in document");
    assert_eq!(child.base().x, Some(10.0));
    assert_eq!(child.base().y, Some(12.0));
    assert_eq!(child.width_px(), Some(30.0));
    assert_eq!(child.height_px(), Some(20.0));
}

#[test]
fn scale_handle_is_a_preview_until_release_and_escape_leaves_no_undo() {
    let mut host = WidgetHost::new();
    seed_container(&mut host);
    host.editor_state.editor_ui.home.hide();
    assert!(host.apply_tool_shortcut("k"));
    let start = screen(&host, 220.0, 180.0);
    let to = screen(&host, 280.0, 190.0);
    let original = host.editor_state.doc.clone();
    assert!(host.apply_press(start.x, start.y, VW, VH));
    assert!(host.apply_cursor_move(to.x, to.y));
    assert_eq!(host.editor_state.doc, original);
    assert!(!host.editor_state.history.can_undo());
    let (preview, _) = host
        .scale_gesture
        .as_ref()
        .unwrap()
        .preview(&host.editor_state, &host.scene_cache)
        .unwrap();
    assert_eq!(
        preview
            .active_page()
            .unwrap()
            .find("box")
            .unwrap()
            .bounds
            .size,
        Point2D::new(180., 120.)
    );
    assert!(host.apply_escape());
    host.apply_release_with_viewport(VW, VH);
    assert_eq!(host.editor_state.doc, original);
    assert!(!host.editor_state.history.can_undo());
    assert!(host.apply_press(start.x, start.y, VW, VH));
    assert!(host.apply_cursor_move(to.x, to.y));
    assert!(host.apply_release_with_viewport(VW, VH));
    assert_eq!((box_bounds(&host).w, box_bounds(&host).h), (180., 120.));
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert_eq!(host.editor_state.tool, Tool::Scale);
    assert!(host.editor_state.undo());
    assert_eq!(host.editor_state.doc, original);
}

#[test]
fn unmarked_side_resizes_width_in_move_and_option_scales_about_center_in_scale() {
    let mut host = WidgetHost::new();
    seed_container(&mut host);
    host.editor_state.editor_ui.home.hide();
    host.editor_state.editor_ui.agent_settings.snap_to_objects = false;
    let begin = screen(&host, 220., 123.);
    assert!(host.apply_press(begin.x, begin.y, VW, VH));
    assert!(host.apply_cursor_move(begin.x + 24., begin.y + 12.));
    assert!(host.apply_release_with_viewport(VW, VH));
    assert_eq!((box_bounds(&host).w, box_bounds(&host).h), (144., 80.));
    assert!(host.editor_state.undo());
    host.editor_state_dirty = true;
    assert!(host.apply_tool_shortcut("k"));
    host.set_modifier_alt(true);
    let corner = screen(&host, 220., 180.);
    assert!(host.apply_press(corner.x, corner.y, VW, VH));
    assert!(host.apply_cursor_move(corner.x + 30., corner.y + 10.));
    let (draft, _) = host
        .scale_gesture
        .as_ref()
        .unwrap()
        .preview_geometry(&host.editor_state)
        .unwrap();
    assert_eq!((draft.x, draft.y, draft.w, draft.h), (70., 80., 180., 120.));
    assert_eq!((box_bounds(&host).w, box_bounds(&host).h), (120., 80.));
    assert!(host.apply_release_with_viewport(VW, VH));
    assert_eq!(box_bounds(&host), draft);
    assert_eq!(host.editor_state.history.past.len(), 1);
}

#[test]
fn scale_rotation_zone_snaps_with_shift_and_click_does_not_add_history() {
    let mut host = WidgetHost::new();
    seed(&mut host);
    host.editor_state.editor_ui.home.hide();
    assert!(host.apply_tool_shortcut("k"));
    let p = screen(&host, 232., 192.);
    assert!(host.apply_press(p.x, p.y, VW, VH));
    assert!(host.rotate_drag.is_some());
    assert!(host.apply_release_with_viewport(VW, VH));
    assert!(!host.editor_state.history.can_undo());

    assert!(host.apply_press(p.x, p.y, VW, VH));
    host.set_modifier_shift(true);
    let center = screen(&host, 160., 140.);
    let to = op_editor_ui::widgets::rotate_point(p, center, 27_f32.to_radians());
    assert!(host.apply_cursor_move(to.x, to.y));
    assert!(host.apply_release_with_viewport(VW, VH));
    let degrees = host
        .editor_state
        .selected_node()
        .unwrap()
        .base()
        .rotation
        .unwrap();
    assert!((degrees - 30.0).abs() < 0.001);
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert_eq!(host.editor_state.tool, Tool::Scale);
}

#[test]
fn direct_press_over_a_child_can_become_a_nested_marquee_without_moving_it() {
    let mut host = WidgetHost::new();
    seed_container(&mut host);
    host.editor_state.editor_ui.home.hide();
    host.editor_state.clear_selection();
    host.set_modifier_direct_select(true);
    let p = screen(&host, 115., 119.);
    assert!(host.apply_press(p.x, p.y, VW, VH));
    assert!(host.marquee_drag.as_ref().is_some_and(|m| m.direct));
    assert!(host.apply_release_with_viewport(VW, VH));
    assert_eq!(host.editor_state.selection.anchor, NodeId::new("child"));

    assert!(host.apply_press(p.x, p.y, VW, VH));
    assert!(host.marquee_drag.as_ref().is_some_and(|m| m.direct));
    assert!(host.apply_cursor_move(p.x + 20., p.y + 9.));
    assert!(host.apply_release_with_viewport(VW, VH));
    assert_eq!(host.editor_state.selection.set, vec![NodeId::new("child")]);
    let child = host.editor_state.selected_node().unwrap();
    assert_eq!((child.base().x, child.base().y), (Some(10.), Some(12.)));
    assert!(!host.editor_state.history.can_undo());
}

#[test]
fn scale_snaps_side_to_witness_and_clears_its_guide_on_escape() {
    let mut host = WidgetHost::new();
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0.0","children":[
      {"type":"rectangle","id":"box","x":100,"y":100,"width":120,"height":80},
      {"type":"rectangle","id":"witness","x":282,"y":240,"width":65,"height":40}
    ]}"#,
    )
    .unwrap()
    .value;
    host.editor_state = op_editor_core::EditorState::from_document(doc);
    host.editor_state.editor_ui.home.hide();
    host.editor_state.viewport.pan_x = 400.0;
    host.editor_state.set_single_selection(NodeId::new("box"));
    host.editor_state_dirty = true;
    assert!(host.apply_tool_shortcut("k"));
    let p = screen(&host, 220., 125.);
    assert!(host.apply_press(p.x, p.y, VW, VH));
    assert!(host.apply_cursor_move(p.x + 58., p.y));
    let (rect, _) = host
        .scale_gesture
        .as_ref()
        .unwrap()
        .preview_geometry(&host.editor_state)
        .unwrap();
    assert!((rect.x + rect.w - 282.0).abs() < 0.001);
    assert!(host
        .editor_state
        .editor_ui
        .active_guides
        .iter()
        .any(|g| g.vertical && g.pos == 282.0));
    assert!(host.apply_escape());
    assert!(host.editor_state.editor_ui.active_guides.is_empty());
    assert_eq!(box_bounds(&host).w, 120.0);
    assert!(!host.editor_state.history.can_undo());
}
