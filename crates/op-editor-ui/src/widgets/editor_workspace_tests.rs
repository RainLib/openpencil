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
    assert_eq!(wide.sidebar, Rect::xywh(8.0, 56.0, 378.0, 838.0));
    assert_eq!(composer, Rect::xywh(8.0, 902.0, 378.0, 119.0));
    assert_eq!(wide.inspector.origin, Point2D::new(1069.0, 52.0));
    assert_eq!(wide.inspector.size.x, 221.0);
    assert_eq!(wide.inspector.origin.y + wide.inspector.size.y, 1021.0);
    let rail = geometry::toolbar_rect_for(&state, 1298.0, 1029.0);
    let height = if cfg!(target_arch = "wasm32") {
        468.0
    } else {
        424.0
    };
    assert_eq!(
        rail,
        Rect::xywh(394.0, (1029.0 - height) / 2.0, 36.0, height)
    );
    assert_eq!(
        Toolbar::for_editor(&state).sidebar_button_rect(rail),
        if cfg!(target_arch = "wasm32") {
            Rect::xywh(398.0, 284.5, 28.0, 28.0)
        } else {
            Rect::ZERO
        }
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
        assert_eq!(dock.inspector_open, w >= 768.0);
        assert!(
            status.origin.x + status.size.x <= dock.canvas.origin.x + dock.canvas.size.x - INSET
        );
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
fn expanded_chat_owns_the_viewport_and_restores_the_comment_workspace() {
    let mut state = selected_editor();
    state.editor_ui.enter_chat_tab();
    let (w, h) = (820.0, 760.0);
    let origin = geometry::canvas_origin(&state);
    let camera = state.viewport;
    let preferred = state.editor_ui.editor_sidebar_width;
    op_editor_core::comment_ui::toggle_comment_mode(&mut state);

    let regular = EditorWorkspaceLayout::new(&state, w, h);
    assert_eq!(regular.sidebar.size.x, 300.0);
    assert_eq!(regular.canvas.size.x, 224.0);
    let zoom = geometry::status_bar_rect(&state, w, h).unwrap();
    state.editor_ui.pinned_chat_header.expanded = true;
    let expanded = EditorWorkspaceLayout::new(&state, w, h);
    assert_eq!(expanded.sidebar, regular.sidebar);
    assert_eq!(geometry::status_bar_rect(&state, w, h), Some(zoom));
    assert!(expanded.canvas.contains(zoom.origin));
    assert!(!geometry::over_canvas(&state, 500.0, 320.0, w, h));
    assert_eq!(geometry::canvas_origin(&state), origin);
    assert_eq!(state.viewport, camera);

    state.editor_ui.pinned_chat_header.expanded = false;
    op_editor_core::comment_ui::toggle_comment_mode(&mut state);
    assert_eq!(state.editor_ui.editor_sidebar_width, preferred);
    assert_eq!(
        EditorWorkspaceLayout::new(&state, w, h).sidebar.size.x,
        preferred
    );
}

#[test]
fn compact_inspector_routes_reserve_header_and_fields_without_moving_selection() {
    use crate::accessibility_regions::chrome_control_present;
    use crate::widgets::PropertyPanel;
    use InspectorPresentation::*;

    let mut state = selected_editor();
    state.editor_ui.reduced_motion = true;
    let camera = state.viewport;
    let selection = state.selection.clone();
    let doc = serde_json::to_value(&state.doc).unwrap();
    let w = 562.0;
    let h = 720.0;
    state.sync_inspector_viewport(w);
    assert_eq!(state.inspector_presentation(), Hidden);
    assert_eq!(
        EditorWorkspaceLayout::canvas(&state, w, h),
        Rect::xywh(386.0, 52.0, 176.0, 668.0)
    );
    assert!(!chrome_control_present(&state, 2010, w, h));
    assert!(PropertyPanel::for_selection(&state).is_none());
    state.toggle_inspector_disclosure(w);
    assert!(!state.editor_ui.property_panel_collapsed);

    geometry::toggle_editor_sidebar(&mut state);
    state.editor_ui.sample_editor_chrome(1000);
    assert_eq!(state.inspector_presentation(), Header);
    let header = editor_panel_chrome::collapsed_inspector_header(&state, w, h).unwrap();
    assert_eq!(header, Rect::xywh(333.0, 52.0, 221.0, 40.0));
    assert_eq!(EditorWorkspaceLayout::canvas(&state, w, h).size.x, w);
    assert!(!geometry::over_canvas(&state, 500.0, 72.0, w, h));
    assert!(geometry::over_canvas(&state, 500.0, 110.0, w, h));
    assert!(chrome_control_present(&state, 2010, w, h));
    assert!(PropertyPanel::for_selection(&state).is_none());

    state.toggle_inspector_disclosure(w);
    assert_eq!(state.inspector_presentation(), Full);
    assert_eq!(EditorWorkspaceLayout::canvas(&state, w, h).size.x, 333.0);
    assert!(PropertyPanel::for_selection(&state).is_some());
    assert!(editor_panel_chrome::collapsed_inspector_header(&state, w, h).is_none());
    // An Agent tab can also open the sidebar without invoking its button.
    state.ui.property_focus = Some(op_editor_core::ui_draft::PropertyFocus::PositionX);
    state.editor_ui.sidebar_open = true;
    state.sync_inspector_viewport(w);
    assert_eq!(state.inspector_presentation(), Hidden);
    assert!(state.ui.property_focus.is_none());
    geometry::toggle_editor_sidebar(&mut state);
    assert_eq!(state.inspector_presentation(), Full);
    state.toggle_inspector_disclosure(w);
    assert_eq!(state.inspector_presentation(), Header);
    assert!(state.editor_ui.property_panel_collapsed);
    state.sync_inspector_viewport(1100.0);
    assert_eq!(state.inspector_presentation(), Header);
    assert_eq!(state.viewport, camera);
    assert_eq!(state.selection, selection);
    assert_eq!(serde_json::to_value(&state.doc).unwrap(), doc);
}

#[test]
fn automatic_inspector_presentation_preserves_wide_state_and_drops_hidden_focus() {
    use op_editor_core::{
        editor_ui_state::editor_chrome_motion::ChromeControl, ui_draft::PropertyFocus,
    };
    use InspectorPresentation::*;

    let mut wide = selected_editor();
    let doc = serde_json::to_value(&wide.doc).unwrap();
    wide.sync_inspector_viewport(820.0);
    assert_eq!(wide.inspector_presentation(), Full);
    wide.ui.property_focus = Some(PropertyFocus::PositionX);
    wide.ui.property_input.set_text("59999");
    wide.ui.property_input_draft = "59999".into();
    wide.editor_ui.editor_chrome_motion.keyboard_focus = Some(ChromeControl::Inspector);
    wide.sync_inspector_viewport(767.0);
    assert_eq!(wide.inspector_presentation(), Hidden);
    assert!(wide.ui.property_focus.is_none());
    assert!(wide.ui.property_input_draft.is_empty());
    assert!(wide.editor_ui.editor_chrome_motion.keyboard_focus.is_none());
    assert!(!wide.editor_ui.property_panel_collapsed);
    assert_eq!(serde_json::to_value(&wide.doc).unwrap(), doc);
    wide.sync_inspector_viewport(768.0);
    assert_eq!(wide.inspector_presentation(), Full);
    wide.toggle_inspector_disclosure(768.0);
    for (width, mode) in [(760.0, Hidden), (820.0, Header), (1100.0, Header)] {
        wide.sync_inspector_viewport(width);
        assert_eq!(wide.inspector_presentation(), mode);
        assert!(wide.editor_ui.property_panel_collapsed);
    }

    let mut fresh = selected_editor();
    fresh.sync_inspector_viewport(760.0);
    assert_eq!(fresh.inspector_presentation(), Hidden);
    fresh.sync_inspector_viewport(820.0);
    assert_eq!(fresh.inspector_presentation(), Header);
    assert!(!fresh.editor_ui.property_panel_collapsed);
}

#[test]
fn professional_sidebar_and_toolbar_follow_the_measured_canvas_boundary() {
    let mut state = selected_editor();
    state.sync_inspector_viewport(820.0); // Start with the full Inspector.
    let height = 720.0;
    for (w, left, right) in [
        (820.0, 386.0, 591.0),
        (768.0, 386.0, 539.0),
        (767.0, 386.0, 767.0),
        (640.0, 386.0, 640.0),
        (600.0, 386.0, 600.0),
        (562.0, 386.0, 562.0),
        (548.0, 386.0, 548.0),
        (443.0, 386.0, 443.0),
        (442.0, 386.0, 442.0),
        (441.0, 385.0, 441.0),
        (440.0, 384.0, 440.0),
        (65.0, 9.0, 65.0),
        (64.0, 8.0, 64.0),
        (63.0, 7.0, 63.0),
        (56.0, 0.0, 56.0),
        (52.0, 0.0, 52.0),
        (0.0, 0.0, 0.0),
        (-2.0, 0.0, 0.0),
    ] {
        state.sync_inspector_viewport(w);
        let dock = EditorWorkspaceLayout::new(&state, w, height);
        let rail = geometry::layer_panel_rect_at(&state, w, height);
        assert_eq!(rail, dock.sidebar);
        assert_eq!(rail.size.x, (left - INSET).max(0.0));
        assert_eq!(rail.origin.x + rail.size.x, left);
        assert_eq!(
            geometry::usable_canvas_rect(&state, w, height),
            Rect::xywh(left, 52.0, right - left, 668.0)
        );
        let toolbar = geometry::toolbar_rect_for(&state, w, height);
        if right - left > 52.0 {
            assert_eq!(toolbar.origin.x, left + 8.0);
            assert_eq!(toolbar.origin.x + toolbar.size.x, left + 44.0);
        } else {
            assert_eq!(toolbar, Rect::ZERO);
            assert!(!crate::accessibility_regions::chrome_control_present(
                &state, 3010, w, height
            ));
        }
    }
}

#[test]
fn clamped_sidebar_preserves_preference_camera_and_authored_shape() {
    let mut state = selected_editor();
    state.editor_ui.editor_sidebar_width = 560.0;
    state.editor_ui.reduced_motion = true;
    state.editor_ui.sample_editor_chrome(1000);
    let doc = serde_json::to_value(&state.doc).unwrap();
    let h = 720.0;
    state.sync_inspector_viewport(820.0);
    let dock = EditorWorkspaceLayout::new(&state, 820.0, h);
    assert_eq!(dock.inspector.origin.x, 591.0); // Keep the full Inspector on-screen.
    assert_eq!(dock.canvas.size.x, 56.0);
    assert_eq!(dock.sidebar.size.x, 527.0);
    state.sync_inspector_viewport(562.0);
    assert_eq!(
        geometry::layer_panel_rect_at(&state, 562.0, h).size.x,
        498.0
    );
    let cursor = Point2D::new(553.0, 370.0);
    assert!(geometry::over_canvas(&state, cursor.x, cursor.y, 562.0, h));
    let doc_at =
        |state: &EditorState| geometry::canvas_doc_point_unclamped(state, cursor.x, cursor.y);
    let anchor = doc_at(&state);
    let zoom_range = state.canvas_zoom_range();
    state.viewport.zoom_at_in_range(cursor, 120.0, zoom_range);
    assert!((doc_at(&state) - anchor).length() < 0.001);
    let camera = state.viewport;
    geometry::toggle_editor_sidebar(&mut state);
    state.editor_ui.sample_editor_chrome(1001);
    assert_eq!(geometry::usable_canvas_rect(&state, 562.0, h).origin.x, 0.0);
    geometry::toggle_editor_sidebar(&mut state);
    state.editor_ui.sample_editor_chrome(1002);
    assert_eq!(
        geometry::layer_panel_rect_at(&state, 562.0, h).size.x,
        498.0
    );
    state.sync_inspector_viewport(1100.0);
    assert_eq!(
        geometry::layer_panel_rect_at(&state, 1100.0, h).size.x,
        560.0
    );
    assert_eq!(state.editor_ui.editor_sidebar_width, 560.0);
    assert_eq!(state.viewport, camera);
    assert!((doc_at(&state) - anchor).length() < 0.001);
    assert_eq!(serde_json::to_value(&state.doc).unwrap(), doc);
}

#[test]
fn compact_sidebar_body_and_tools_share_their_painted_and_accessible_edges() {
    use crate::accessibility_regions::{editor_tree_update, RegionPlacement};
    use crate::layout_scene::LayoutScene;
    use crate::widgets::test_capture_backend::CaptureBackend;
    use crate::widgets::{LayerPanel, PaintCx, Widget};
    let mut state = selected_editor();
    let (w, h) = (562.0, 720.0);
    state.sync_inspector_viewport(w);
    let rail = geometry::toolbar_rect_for(&state, w, h);
    let toolbar = Toolbar::for_editor(&state);
    let panel = LayerPanel::from_editor(&state);
    let tree = editor_tree_update(
        &state,
        &LayoutScene {
            pages: Vec::new(),
            active_page_index: 0,
        },
        &panel,
        0,
        RegionPlacement {
            viewport_width: w,
            viewport_height: h,
            ai_chat_rect: None,
            chat_owner: 0,
            status_bar_rect: None,
            slides_rail: None,
            dashboard_trigger: Rect::ZERO,
            file_menu_trigger: Rect::ZERO,
        },
    );
    let edges = |id| {
        let rect = tree
            .nodes
            .iter()
            .find(|(n, _)| n.0 == id)
            .unwrap()
            .1
            .bounds()
            .unwrap();
        (rect.x0, rect.x1)
    };
    assert_eq!(edges(1000), (8.0, 386.0));
    assert_eq!(edges(4000), (386.0, 562.0));
    assert_eq!(edges(3000), (394.0, 430.0));
    let mut backend = CaptureBackend::default();
    toolbar.paint(
        &mut PaintCx {
            backend: &mut backend,
        },
        rail,
    );
    let capsule = backend.round_fills[0].0;
    assert_eq!((capsule.origin.x, capsule.size.x), (394.0, 36.0));
    assert!(!geometry::over_canvas(&state, 384.0, 590.0, w, h));
    assert!(geometry::over_canvas(
        &state,
        395.0,
        rail.origin.y + rail.size.y + 2.0,
        w,
        h
    ));
    assert!(!geometry::over_canvas(&state, 399.0, 265.0, w, h));
    assert!(geometry::over_canvas(&state, 431.0, 265.0, w, h));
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
        let point = rail.origin + Point2D::splat(18.0);
        assert!(!geometry::over_canvas(
            &state, point.x, point.y, 1298.0, 1029.0
        ));
        let top_control = if cfg!(target_arch = "wasm32") {
            super::super::ToolbarHit::Action(op_editor_core::ToolbarAction::ToggleSidebar)
        } else {
            super::super::ToolbarHit::Tool(op_editor_core::Tool::Select)
        };
        assert_eq!(toolbar.hit_test(rail, point), Some(top_control));
        let top = top_bar_rect(1298.0);
        let bar = super::super::TopBar::for_editor(&state);
        let control = bar
            .button_rect(top, op_editor_core::TopBarButton::ToggleSidebar)
            .unwrap();
        assert_eq!(
            bar.hit_test(top, control.origin + control.size * 0.5),
            Some(super::super::TopBarHit::ToggleSidebar)
        );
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
        Rect::xywh(215.0, 945.0, 639.0, 72.0)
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
    assert_eq!(move_box, Rect::xywh(20.0, 816.0, 551.0, 72.0));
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
    assert_eq!(scale_box, Rect::xywh(90.5, 816.0, 639.0, 72.0));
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
    assert_eq!(draft, Rect::xywh(90.5, 764.5, 639.0, 123.5));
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
