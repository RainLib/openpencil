use super::*;
use crate::layout_scene::LayoutScene;
use crate::widgets::{PropertyPanel, PropertyPanelAction};
use crate::{Point2D, Rect};
use op_editor_core::primary_gradient::{self as model, GradientField as Field};
use op_editor_core::{EditorState, NodeId, PropertyFocus};

fn tuple(r: Rect) -> (f32, f32, f32, f32) {
    (r.origin.x, r.origin.y, r.size.x, r.size.y)
}
fn center(r: Rect) -> Point2D {
    Point2D::new(r.origin.x + r.size.x / 2.0, r.origin.y + r.size.y / 2.0)
}
fn inspector(w: f32) -> Rect {
    Rect::xywh(w - 229.0, 52.0, 221.0, 700.0)
}

fn state() -> EditorState {
    let doc = jian_ops_schema::load_str(include_str!(
        "../../../../../docs/testing/r122-svg-import-reference/editable.op"
    ))
    .expect("R122 fixture")
    .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.visible = false;
    state.set_single_selection(NodeId::new("n7"));
    state
}

#[test]
fn primary_linear_geometry_matches_both_r124_viewports() {
    for (w, x) in [(1100.0, 603.0), (760.0, 263.0)] {
        let inspector = inspector(w);
        let entry = Rect::xywh(inspector.origin.x + 16.0, 572.0, 90.0, 24.0);
        let pop = Layout::new(inspector, entry, 2, 0.0, w, 760.0);
        assert_eq!(tuple(pop.frame), (x, 467.5, 264.0, 233.0));
        assert_eq!(tuple(pop.rail()), (x + 13.0, 573.5, 238.0, 24.0));
        assert_eq!(tuple(pop.handle(1.0)), (x + 241.0, 561.5, 20.0, 24.0));
        assert_eq!(tuple(pop.row(0).position), (x + 13.0, 633.5, 56.0, 24.0));
        assert_eq!(tuple(pop.row(0).hex), (x + 73.0, 633.5, 93.0, 24.0));
        assert_eq!(tuple(pop.row(0).opacity), (x + 167.0, 633.5, 56.0, 24.0));
        assert_eq!(tuple(pop.nested(0).frame), (x - 28.0, 335.5, 226.0, 298.0));
        assert_eq!(
            tuple(Layout::new(inspector, entry, 3, 0.0, w, 760.0).frame),
            (x, 453.5, 264.0, 261.0)
        );
    }
}

#[test]
fn primary_linear_entry_and_dismissal_keep_the_real_path_and_refocus_name() {
    let w = 1100.0;
    let pane = inspector(w);
    let mut state = state();
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let entry = entry_rect(&panel, pane).unwrap();
    assert_eq!(tuple(entry).2, 90.0);
    assert_eq!(
        panel.hit_test_action(
            pane,
            Point2D::new(entry.origin.x + 12.0, entry.origin.y + 12.0)
        ),
        Some(PropertyPanelAction::TogglePrimaryLinearGradient)
    );
    assert_eq!(
        panel.hit_test_action(
            pane,
            Point2D::new(entry.origin.x + 50.0, entry.origin.y + 12.0)
        ),
        Some(PropertyPanelAction::TogglePrimaryLinearGradient)
    );
    assert_eq!(
        panel.hit_test_action(
            pane,
            Point2D::new(entry.origin.x + entry.size.x + 6.0, entry.origin.y + 12.0)
        ),
        Some(PropertyPanelAction::ToggleFillTypePicker(0))
    );
    assert!(model::open(&mut state));
    assert!(keep_empty_canvas(&mut state));
    assert!(model::session(&state).is_some());
    let point = center(name_rect(pane, pane.origin.y + panel.pinned_height()));
    assert_eq!(
        press(
            &mut state,
            &LayoutScene::default(),
            pane,
            w,
            760.0,
            point,
            0
        ),
        Press::Closed
    );
    assert_eq!(panel.hit_test(pane, point), Some(PropertyFocus::NodeName));
    assert!(model::session(&state).is_none());
    assert_eq!(state.selection.anchor, NodeId::new("n7"));
}

#[test]
fn primary_linear_tab_and_nested_escape_are_owned_by_the_popover() {
    let w = 760.0;
    let pane = inspector(w);
    let scene = LayoutScene::default();
    let mut state = state();
    assert!(model::open(&mut state));
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let layout = Layout::from_editor(&state, &panel, pane, w, 760.0).unwrap();
    let tap =
        |state: &mut EditorState, point: Point2D| press(state, &scene, pane, w, 760.0, point, 1);
    let row = layout.row(0);
    let hex = Point2D::new(row.hex.origin.x + 44.0, row.hex.origin.y + 12.0);
    assert_eq!(tap(&mut state, hex), Press::Handled);
    assert_eq!(
        state.ui.property_focus,
        Some(PropertyFocus::LinearGradient(Field::Hex(0)))
    );
    assert!(tab(&mut state, &scene, pane, w, 760.0, false, 2));
    assert_eq!(
        state.ui.property_focus,
        Some(PropertyFocus::LinearGradient(Field::Opacity(0)))
    );
    assert!(tab(&mut state, &scene, pane, w, 760.0, true, 3));
    assert_eq!(
        state.ui.property_focus,
        Some(PropertyFocus::LinearGradient(Field::Hex(0)))
    );
    assert_eq!(tap(&mut state, center(row.swatch)), Press::Handled);
    assert_eq!(model::session(&state).unwrap().nested_stop, Some(0));
    assert_eq!(
        tap(&mut state, center(layout.nested(0).inputs[0])),
        Press::Handled
    );
    state.ui.property_input.set_text("247");
    assert!(escape(&mut state));
    assert!(state.ui.property_focus.is_none());
    assert_eq!(model::session(&state).unwrap().swatch_focus, Some(0));
    assert!(tab(&mut state, &scene, pane, w, 760.0, false, 4));
    state.ui.property_input.set_text("123ABC");
    assert!(escape(&mut state));
    assert!(model::session(&state).is_none());
    assert!(state.history.past.is_empty());
    assert_eq!(state.selection.anchor, NodeId::new("n7"));
    assert_eq!(model::stops(&state).unwrap()[0].color, "#08bb68");
}

#[test]
fn primary_linear_popup_does_not_replace_radial_controls() {
    let mut state = state();
    assert!(state.set_selected_fill_type(op_editor_core::FillType::RadialGradient));
    assert!(!model::open(&mut state));
    let panel = PropertyPanel::for_selection(&state).unwrap();
    assert!(!panel.visible_sections().primary_linear_editor);
    assert!(entry_rect(&panel, inspector(1100.0)).is_none());
}
