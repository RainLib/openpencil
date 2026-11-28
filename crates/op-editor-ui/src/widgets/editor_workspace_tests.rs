use super::*;
use crate::widgets::{editor_panel_chrome, host_canvas_geometry as geometry, Toolbar};
use crate::Point2D;
use op_editor_core::{NodeId, Viewport};

const FIXTURE: &str = include_str!("../../../../docs/testing/fixtures/editor-ux-pair.op");

fn selected_editor() -> EditorState {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
    state.editor_ui.home.hide();
    state.set_single_selection(NodeId::new("square-card"));
    state.viewport.pan(330.0, 230.0);
    state
}

#[test]
fn measured_wide_geometry_and_nonoverlap_at_narrow_widths() {
    let state = selected_editor();
    let wide = EditorWorkspaceLayout::new(&state, 1298.0, 1029.0);
    let composer = wide
        .composer
        .unwrap()
        .rect(&AIChatPlaceholder::from_editor(&state));
    assert_eq!(wide.stage, Rect::xywh(0.0, 0.0, 1298.0, 1029.0));
    assert_eq!(wide.sidebar, Rect::xywh(8.0, 52.0, 378.0, 870.0));
    assert_eq!(composer, Rect::xywh(8.0, 930.0, 378.0, 91.0));
    assert_eq!(wide.inspector.origin, Point2D::new(1069.0, 52.0));
    assert_eq!(wide.inspector.size.x, 221.0);
    let rail = geometry::toolbar_rect_for(&state, 1298.0, 1029.0);
    assert_eq!(rail, Rect::xywh(394.0, 312.5, 36.0, 404.0));
    assert_eq!(
        Toolbar::for_editor(&state).sidebar_button_rect(rail),
        Rect::xywh(398.0, 316.5, 28.0, 28.0)
    );

    for w in [820.0, 710.0] {
        let dock = EditorWorkspaceLayout::new(&state, w, 760.0);
        let composer = dock
            .composer
            .unwrap()
            .rect(&AIChatPlaceholder::from_editor(&state));
        let status = geometry::status_bar_rect(&state, w, 760.0).unwrap();
        assert!(dock.canvas.size.x >= MIN_CANVAS_WIDTH);
        assert!((dock.canvas.origin.x - dock.sidebar.origin.x - dock.sidebar.size.x).abs() < 0.001);
        assert!(composer.origin.x + composer.size.x <= dock.canvas.origin.x);
        assert!(composer.origin.y >= dock.sidebar.origin.y + dock.sidebar.size.y + INSET);
        assert!(status.origin.x + status.size.x <= dock.inspector.origin.x - INSET);
        assert!(!geometry::over_canvas(
            &state,
            composer.origin.x + 40.0,
            composer.origin.y + 15.0,
            w,
            760.0
        ));
    }
}

#[test]
fn halfway_motion_uses_one_clock_for_hit_boxes_composer_and_camera() {
    let mut state = selected_editor();
    state.editor_ui.sample_editor_chrome(1000);
    let before = state.viewport;
    geometry::toggle_editor_sidebar(&mut state);
    for (ms, fraction) in [
        (1100, 1.0),
        (1137, 0.43),
        (1175, 0.16),
        (1212, 0.04),
        (1250, 0.0),
    ] {
        state.editor_ui.sample_editor_chrome(ms);
        let dock = EditorWorkspaceLayout::new(&state, 1298.0, 1029.0);
        assert!((dock.canvas.origin.x - dock.sidebar.origin.x - dock.sidebar.size.x).abs() < 0.001);
        assert_eq!(
            state.viewport, before,
            "sidebar cannot move the drawing at {ms}"
        );
        assert!(
            (sidebar_fraction(&state) - fraction).abs() < 0.05,
            "{ms} {dock:?}"
        );
        let rail = geometry::toolbar_rect_for(&state, 1298.0, 1029.0);
        assert_eq!(rail.origin.x, dock.canvas.origin.x + INSET);
        let toolbar = Toolbar::for_editor(&state);
        let control = toolbar.sidebar_button_rect(rail);
        let point = control.origin + control.size * 0.5;
        assert_eq!(
            toolbar.hit_test(rail, point),
            Some(super::super::ToolbarHit::Action(
                op_editor_core::ToolbarAction::ToggleSidebar
            ))
        );
        assert!(!geometry::over_canvas(
            &state, point.x, point.y, 1298.0, 1029.0
        ));
        assert_eq!(dock.stage.origin, Point2D::ZERO);
        assert_eq!(
            geometry::canvas_doc_point_unclamped(&state, 388.0, 310.0),
            Point2D::new(58.0, 80.0)
        );
    }
    let closed = EditorWorkspaceLayout::new(&state, 1298.0, 1029.0);
    assert_eq!(
        closed
            .composer
            .unwrap()
            .rect(&AIChatPlaceholder::from_editor(&state)),
        Rect::xywh(215.0, 973.0, 639.0, 44.0)
    );
    assert_eq!(state.editor_ui.editor_chrome_motion.deadline(1250), None);
    assert!(editor_panel_chrome::inspector_button_at(&state, 1298.0, 1029.0).is_some());
}

#[test]
fn floating_composer_uses_the_floor_available_to_the_current_tool() {
    use crate::widgets::StatusBar;
    use op_editor_core::{selection_scale::ScaleSelection, StatusBarButton, Tool};

    let mut state = selected_editor();
    state.editor_ui.sidebar_open = false;
    let (w, h) = (820.0, 900.0);
    let move_box = canvas_composer_rect(&state, w, h).unwrap();
    let move_status = geometry::status_bar_rect(&state, w, h).unwrap();
    assert_eq!(move_box, Rect::xywh(20.0, 844.0, 551.0, 44.0));
    assert_eq!(move_status.origin.x + move_status.size.x, 583.0);
    let overlaps = Point2D::new(510.0, 876.0);
    assert!(move_box.contains(overlaps));
    assert_eq!(
        StatusBar::editor_pointer(&state, move_status, overlaps, (w, h), false),
        (false, None)
    );
    let composer = AIChatPlaceholder::from_editor(&state);
    assert!(matches!(
        composer.hit_test(move_box, overlaps),
        Some(crate::widgets::AIChatHit::Inside)
    ));
    let edit = Point2D::new(220.0, 866.0);
    assert!(matches!(
        composer.hit_test(move_box, edit),
        Some(crate::widgets::AIChatHit::FocusInput | crate::widgets::AIChatHit::SelectInputText(_))
    ));

    let source = ScaleSelection::capture(&state, |_| state.selection_bounds());
    assert!(source.is_some());
    state.tool = Tool::Scale;
    state.ui.scale_inspector.replace_source(source, false);
    let scale_box = canvas_composer_rect(&state, w, h).unwrap();
    let scale_status = geometry::status_bar_rect(&state, w, h).unwrap();
    assert_eq!(scale_box, Rect::xywh(90.5, 844.0, 639.0, 44.0));
    assert_eq!(scale_status.origin.x + scale_status.size.x, 812.0);
    let plus = Point2D::new(796.0, 876.0);
    assert_eq!(
        StatusBar::editor_pointer(&state, scale_status, plus, (w, h), false),
        (true, Some(StatusBarButton::ZoomIn))
    );

    state.chat.focused = true;
    state.chat.set_input_text("one line");
    assert_eq!(canvas_composer_rect(&state, w, h), Some(scale_box));
    state.chat.set_input_text("first\nsecond");
    let draft = canvas_composer_rect(&state, w, h).unwrap();
    assert_eq!(draft, Rect::xywh(90.5, 792.5, 639.0, 95.5));
    state.chat.focused = false;
    assert_eq!(canvas_composer_rect(&state, w, h), Some(draft));
}

#[test]
fn a_reversing_dock_has_no_position_jump_and_reduce_snaps() {
    let mut state = selected_editor();
    state.editor_ui.sample_editor_chrome(1000);
    geometry::toggle_editor_sidebar(&mut state);
    state.editor_ui.sample_editor_chrome(1100);
    state.editor_ui.sample_editor_chrome(1140);
    let before = sidebar_fraction(&state);
    geometry::toggle_editor_sidebar(&mut state);
    state.editor_ui.sample_editor_chrome(1140);
    assert_eq!(before, sidebar_fraction(&state));
    state.editor_ui.sample_editor_chrome(1180);
    assert!(sidebar_fraction(&state) > before);
    state.editor_ui.reduced_motion = true;
    geometry::toggle_editor_sidebar(&mut state);
    state.editor_ui.sample_editor_chrome(1181);
    assert_eq!(sidebar_fraction(&state), 0.0);
    assert_eq!(state.editor_ui.editor_chrome_motion.deadline(1181), None);
    assert_ne!(state.viewport, Viewport::IDENTITY);
}

#[test]
fn an_import_lands_in_the_visible_canvas_and_remains_one_undo() {
    let mut state = selected_editor();
    let camera = state.viewport;
    let before = state.active_children().len();
    let history = state.history.past.len();
    let svg = r#"<svg width="30" height="20"><rect width="30" height="20"/></svg>"#;
    assert_eq!(state.import_svg(&mut 0, svg, (-130.0, -280.0)), 1);
    place_imported_selection(&mut state, 820.0, 760.0);
    let art = state.selection_bounds().unwrap();
    let center = EditorWorkspaceLayout::canvas(&state, 820.0, 760.0);
    let midpoint = center.origin + center.size * 0.5;
    assert_eq!(
        Point2D::new((art.x + art.w * 0.5) as f32, (art.y + art.h * 0.5) as f32),
        state.viewport.to_document(midpoint)
    );
    assert!(geometry::over_canvas(
        &state, midpoint.x, midpoint.y, 820.0, 760.0
    ));
    assert_eq!(state.viewport, camera);
    assert_eq!(state.history.past.len(), history + 1);
    assert!(state.undo());
    assert_eq!(state.active_children().len(), before);
}
