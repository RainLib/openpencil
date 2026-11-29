use super::*;
use crate::{test_support::state_with, NodeId, PenNodeExt};

const FIXTURE: &str = include_str!("../../../docs/testing/r258-svg-complex/complex-paint.svg");

fn imported() -> (EditorState, NodeId) {
    let mut state = state_with(Vec::new());
    assert_eq!(
        state.import_svg_named(&mut 1, FIXTURE, (0., 0.), Some("R258")),
        9
    );
    let path = state.active_children()[0]
        .children()
        .unwrap()
        .iter()
        .find(|node| node.base().name.as_deref() == Some("inherited-dash"))
        .unwrap();
    let id = NodeId::new(path.id_str());
    state.set_single_selection(id.clone());
    (state, id)
}

fn stroke(state: &EditorState) -> &PenStroke {
    authorable_path(state.selected_node().unwrap())
        .unwrap()
        .stroke
        .as_ref()
        .unwrap()
}

#[test]
fn path_stroke_intervals_keep_phase_geometry_paint_and_one_undo_each() {
    let (mut state, _) = imported();
    let initial = stroke(&state).clone();
    let frame = state.active_children()[0].clone();
    assert_eq!(initial.dash_pattern.as_deref(), Some(&[12.0_f32, 10.0][..]));
    assert_eq!(initial.dash_offset, Some(3.0));
    for (field, value, expected) in [
        (Interval::Dash, 18.0, vec![18.0, 10.0]),
        (Interval::Gap, 14.0, vec![18.0, 14.0]),
    ] {
        assert!(state.edit_selected_path_stroke(Edit::Interval(field, value)));
        let mut expected_stroke = initial.clone();
        expected_stroke.dash_pattern = Some(expected);
        assert_eq!(stroke(&state), &expected_stroke);
    }
    assert!(!state.edit_selected_path_stroke(Edit::Interval(Interval::Gap, 14.0)));
    assert!(!state.edit_selected_path_stroke(Edit::Interval(Interval::Dash, f32::NAN)));
    assert!(state.undo());
    assert_eq!(
        stroke(&state).dash_pattern.as_deref(),
        Some(&[18.0_f32, 10.0][..])
    );
    assert!(state.undo());
    assert_eq!(state.active_children()[0], frame);
}

#[test]
fn path_stroke_custom_and_style_changes_keep_unrelated_fields() {
    let (mut state, _) = imported();
    let initial = stroke(&state).clone();
    assert!(!state.edit_selected_path_stroke(Edit::Style(Style::Dashed)));
    assert!(state.edit_selected_path_stroke(Edit::Style(Style::Custom)));
    assert_eq!(
        stroke(&state).dash_pattern,
        Some(vec![32.0, 16.0, 8.0, 16.0])
    );
    let custom = parse_pattern("18, 11 7,14, 2").unwrap();
    assert!(state.edit_selected_path_stroke(Edit::Pattern(custom.clone())));
    assert_eq!(stroke(&state).dash_pattern.as_ref(), Some(&custom));
    assert!(!state.edit_selected_path_stroke(Edit::Style(Style::Custom)));
    assert!(!state.edit_selected_path_stroke(Edit::Interval(Interval::Dash, 17.0)));
    assert!(state.edit_selected_path_stroke(Edit::Style(Style::Solid)));
    let mut expected = initial.clone();
    expected.dash_pattern = None;
    assert_eq!(stroke(&state), &expected);
    assert!(state.undo());
    assert_eq!(stroke(&state).dash_pattern.as_ref(), Some(&custom));
    assert!(state.edit_selected_path_stroke(Edit::Style(Style::Solid)));
    assert!(state.edit_selected_path_stroke(Edit::Weight(20.0)));
    assert!(state.edit_selected_path_stroke(Edit::Style(Style::Dashed)));
    expected.thickness = StrokeThickness::Uniform(20.0);
    expected.dash_pattern = Some(vec![80.0, 40.0]);
    assert_eq!(stroke(&state), &expected);
}

#[test]
fn path_stroke_position_cap_join_eye_and_removal_are_real_undoable_edits() {
    let (mut state, _) = imported();
    let initial = stroke(&state).clone();
    assert!(state.edit_selected_path_stroke(Edit::Position(StrokeAlign::Inside)));
    assert!(state.edit_selected_path_stroke(Edit::Cap(StrokeCap::None)));
    assert!(state.edit_selected_path_stroke(Edit::Join(StrokeJoin::Miter)));
    assert!(state.edit_selected_path_stroke(Edit::Opacity(0.45)));
    assert!(state.edit_selected_path_stroke(Edit::ToggleVisibility));
    assert_eq!(solid_paint(stroke(&state)).unwrap().color, "#f2491900");
    assert!(state.set_selected_color(false, "#1974E8"));
    assert_eq!(solid_paint(stroke(&state)).unwrap().color, "#1974e800");
    assert!(state.edit_selected_path_stroke(Edit::ToggleVisibility));
    let mut expected = initial.clone();
    expected.align = Some(StrokeAlign::Inside);
    expected.cap = Some(StrokeCap::None);
    expected.join = Some(StrokeJoin::Miter);
    let paint = solid_paint_mut(&mut expected).unwrap();
    paint.color = "#1974e8".into();
    paint.opacity = Some(0.45);
    assert_eq!(stroke(&state), &expected);
    assert!(state.edit_selected_path_stroke(Edit::Remove));
    assert!(authorable_path(state.selected_node().unwrap())
        .unwrap()
        .stroke
        .is_none());
    assert!(state.undo());
    assert_eq!(stroke(&state), &expected);
}

#[test]
fn path_stroke_aligns_closed_but_rejects_mixed_multi_and_locked_targets() {
    let (mut state, open) = imported();
    let closed = state.active_children()[0]
        .children()
        .unwrap()
        .iter()
        .find(|node| node.base().name.as_deref() == Some("css-color"))
        .unwrap();
    let closed = NodeId::new(closed.id_str());
    state.set_single_selection(closed.clone());
    let initial = state.selected_node().unwrap().clone();
    assert!(state.edit_selected_path_stroke(Edit::Position(StrokeAlign::Outside)));
    assert_eq!(stroke(&state).align, Some(StrokeAlign::Outside));
    assert!(state.undo());
    assert_eq!(state.selected_node(), Some(&initial));
    let Some(PenNode::Path(path)) = find_node_mut(state.active_children_mut(), &closed) else {
        panic!("closed path expected");
    };
    path.d.as_mut().unwrap().push_str(" M5 5L6 6");
    assert!(!state.edit_selected_path_stroke(Edit::Weight(1.0)));
    state.toggle_selection(open.clone());
    assert!(!state.edit_selected_path_stroke(Edit::Remove));
    state.set_single_selection(open.clone());
    find_node_mut(state.active_children_mut(), &open)
        .unwrap()
        .base_mut()
        .locked = Some(true);
    assert!(!state.edit_selected_path_stroke(Edit::Cap(StrokeCap::Square)));
    for bad in ["", "0, 0", "-1, 3", "inf, 5", "4px, 2"] {
        assert!(parse_pattern(bad).is_none(), "{bad}");
    }
    assert!(parse_pattern(&"1 ".repeat(65)).is_none());
}
