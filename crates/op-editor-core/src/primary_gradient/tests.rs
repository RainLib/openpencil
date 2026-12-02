use super::*;
use crate::test_support::{rect, state_with};
use jian_ops_schema::node::PenNode;
use jian_ops_schema::style::{LinearGradientBody, SolidFillBody};

fn fixture() -> EditorState {
    let mut path = rect("gradient", "gradient-target", 22.0, 98.0, 68.0, 22.0);
    let PenNode::Rectangle(n) = &mut path else {
        unreachable!()
    };
    n.container.fill = Some(vec![
        PenFill::LinearGradient(LinearGradientBody {
            angle: Some(90.0),
            box_geometry: None,
            opacity: None,
            blend_mode: None,
            explain: None,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: "#08bb68".into(),
                },
                GradientStop {
                    offset: 1.0,
                    color: "#d92bfc".into(),
                },
            ],
        }),
        PenFill::Solid(SolidFillBody {
            color: "#000001".into(),
            opacity: None,
            blend_mode: None,
            explain: None,
        }),
    ]);
    let mut s = state_with(vec![path, rect("other", "Other", 50.0, 50.0, 10.0, 10.0)]);
    s.set_single_selection(NodeId::new("gradient"));
    assert!(open(&mut s));
    s
}

#[test]
fn primary_linear_rail_insertion_and_drag_merge_into_the_observed_undo() {
    let mut s = fixture();
    let fill = node_fills(s.selected_node().unwrap()).unwrap().to_vec();
    assert!(insert(&mut s, Some(0.37)));
    assert_eq!(stops(&s).unwrap()[1].color, "#55869f");
    assert!(begin_drag(&mut s, GradientDragKind::Position, 1));
    let rev = s.document_revision();
    assert!(update_drag(&mut s, 0.11, 0.0));
    assert!(update_drag(&mut s, 0.23, 0.0));
    assert_eq!(stops(&s).unwrap()[1].offset, 0.60);
    assert_eq!(
        s.document_revision(),
        rev,
        "preview is not a published edit"
    );
    assert!(finish_drag(&mut s));
    assert_ne!(s.document_revision(), rev);
    assert_eq!(s.history.past.len(), 1);
    assert!(s.undo());
    assert_eq!(
        node_fills(s.selected_node().unwrap()).unwrap().as_slice(),
        fill.as_slice()
    );
    assert!(s.redo());
    assert_eq!(
        stops(&s).unwrap()[1],
        GradientStop {
            offset: 0.60,
            color: "#55869f".into()
        }
    );
    assert_eq!(node_fills(s.selected_node().unwrap()).unwrap()[1], fill[1]);
}

#[test]
fn canvas_stop_drag_uses_fractional_travel_without_changing_rail_steps() {
    let mut state = fixture();
    let fraction = 13.25 / 68.0;
    let original = state.doc.clone();
    let rev = state.document_revision();
    assert!(begin_drag(&mut state, GradientDragKind::CanvasPosition, 0));
    assert!(update_drag(&mut state, fraction, 0.0));
    assert_eq!(stops(&state).unwrap()[0].offset, fraction);
    assert_eq!(state.document_revision(), rev);
    assert!(finish_drag(&mut state));
    assert_eq!(state.history.past.len(), 1);
    assert!(state.undo());
    assert_eq!(state.doc, original);
    assert!(state.redo());
    assert_eq!(stops(&state).unwrap()[0].offset, fraction);
    assert!(state.undo());
    assert!(begin_drag(&mut state, GradientDragKind::Position, 0));
    assert!(update_drag(&mut state, fraction, 0.0));
    assert_eq!(stops(&state).unwrap()[0].offset, 0.19);
    assert!(cancel_drag(&mut state));
    assert_eq!(state.doc, original);
}

#[test]
fn canvas_insertion_cancel_and_single_history_step_preserve_the_document() {
    let mut state = fixture();
    let original = state.doc.clone();
    let selection = state.selection.clone();
    let rev = state.document_revision();
    let fraction = 47.0 / 68.0;
    assert_eq!(sample_stop_color(&state, 0.5), Some([113, 115, 178, 255]));
    assert_eq!(state.doc, original);
    for commit in [false, true] {
        assert!(begin_canvas_insert(&mut state, 0.5));
        assert_eq!(stops(&state).unwrap()[1].color, "#7173b2");
        assert!(update_drag(&mut state, fraction - 0.5, 0.0));
        assert_eq!(state.document_revision(), rev);
        assert!(state.history.past.is_empty());
        if !commit {
            assert!(cancel_drag(&mut state));
            assert_eq!(state.doc, original);
            continue;
        }
        assert!(finish_drag(&mut state));
        assert_eq!(state.history.past.len(), 1);
        assert_eq!(stops(&state).unwrap()[1].offset, fraction);
        assert_eq!(state.selection, selection);
        let edited = state.doc.clone();
        let raw = serde_json::to_string(&state.doc).unwrap();
        assert_eq!(jian_ops_schema::load_str(&raw).unwrap().value, edited);
        assert!(state.undo());
        assert_eq!(state.doc, original);
        assert!(!state.history.can_undo());
        assert!(state.redo());
        assert_eq!(state.doc, edited);
    }
}

#[test]
fn canvas_click_without_movement_inserts_once_but_a_stationary_grip_does_not() {
    let mut state = fixture();
    assert!(begin_drag(&mut state, GradientDragKind::CanvasPosition, 0));
    assert!(finish_drag(&mut state));
    assert!(!state.history.can_undo());
    assert!(begin_canvas_insert(&mut state, 0.37));
    assert!(!state.history.can_undo());
    assert!(finish_drag(&mut state));
    assert_eq!(stops(&state).unwrap()[1].offset, 0.37);
    assert!(state.undo());
    assert_eq!(stops(&state).unwrap().len(), 2);
    assert!(!state.history.can_undo());
}

#[test]
fn canvas_preview_and_insert_sample_the_renderers_premultiplied_colors() {
    let mut state = fixture();
    let mut translucent = stops(&state).unwrap().to_vec();
    translucent[0].color = "#ff000000".into();
    translucent[1].color = "#0000ff".into();
    write(&mut state, translucent.clone());
    assert_eq!(sample_stop_color(&state, 0.5), Some([0, 0, 255, 128]));
    assert!(begin_canvas_insert(&mut state, 0.5));
    assert_eq!(stops(&state).unwrap()[1].color, "#0000ff80");
    assert!(cancel_canvas_drag(&mut state));
    assert_eq!(stops(&state).unwrap(), translucent.as_slice());
    assert!(insert(&mut state, Some(0.5)));
    assert_eq!(
        stops(&state).unwrap()[1].color,
        "#80008080",
        "rail interpolation stays unchanged"
    );
}

#[test]
fn primary_linear_plus_uses_a_midpoint_and_cancelling_drag_keeps_history() {
    let mut s = fixture();
    assert!(insert(&mut s, None));
    assert_eq!(
        stops(&s).unwrap()[1],
        GradientStop {
            offset: 0.50,
            color: "#7173b2".into()
        }
    );
    let revision = s.document_revision();
    let before = stops(&s).unwrap().to_vec();
    assert!(begin_drag(&mut s, GradientDragKind::Position, 1));
    assert!(update_drag(&mut s, 0.7, 0.0));
    assert_eq!(stops(&s).unwrap()[2].color, "#7173b2");
    assert!(cancel_drag(&mut s));
    assert_eq!(stops(&s).unwrap(), before.as_slice());
    assert_eq!(s.history.past.len(), 1);
    assert_eq!(s.document_revision(), revision);
    assert!(s.undo());
    assert_eq!(stops(&s).unwrap().len(), 2);
}

#[test]
fn primary_linear_hex_and_opacity_are_separate_fields_and_real_undo_steps() {
    let mut s = fixture();
    assert!(commit_field(&mut s, GradientField::Opacity(0), "50"));
    assert_eq!(stops(&s).unwrap()[0].color, "#08bb6880");
    assert!(!commit_field(&mut s, GradientField::Opacity(0), "50"));
    assert!(commit_field(&mut s, GradientField::Hex(0), "FFB020"));
    assert_eq!(stops(&s).unwrap()[0].color, "#ffb02080");
    assert!(!commit_field(&mut s, GradientField::Hex(0), "#ffb020"));
    assert!(!commit_field(&mut s, GradientField::Hex(0), "123XYZ"));
    assert!(commit_field(&mut s, GradientField::Position(0), "25%"));
    assert_eq!(stops(&s).unwrap()[0].offset, 0.25);
    assert!(s.undo());
    assert_eq!(stops(&s).unwrap()[0].offset, 0.0);
    assert!(s.undo());
    assert_eq!(stops(&s).unwrap()[0].color, "#08bb6880");
    assert!(s.undo());
    assert_eq!(stops(&s).unwrap()[0].color, "#08bb68");
}

#[test]
fn primary_linear_draft_and_held_preview_do_not_follow_selection() {
    let mut s = fixture();
    let original = stops(&s).unwrap().to_vec();
    assert!(begin_drag(&mut s, GradientDragKind::Position, 0));
    assert!(update_drag(&mut s, 0.25, 0.0));
    s.set_single_selection(NodeId::new("other"));
    assert!(!commit_field(&mut s, GradientField::Hex(0), "FFFFFF"));
    assert!(close(&mut s));
    assert!(s.history.past.is_empty());
    s.set_single_selection(NodeId::new("gradient"));
    assert_eq!(stops(&s).unwrap(), original.as_slice());
}

#[test]
fn stop_color_formats_only_project_the_authored_color_until_edit() {
    use GradientField as F;
    use StopColorFormat as Mode;

    let mut s = fixture();
    assert!(commit_field(&mut s, F::Opacity(0), "50"));
    let revision = s.document_revision();
    s.ui.gradient_inspector.as_mut().unwrap().nested_stop = Some(0);
    for (format, expected) in [
        (Mode::Rgba, vec!["8", "187", "104", "0.5"]),
        (Mode::Hex, vec!["08BB68"]),
        (Mode::Css, vec!["rgba(8, 187, 104, 0.5019607843137255)"]),
        (Mode::Hsl, vec!["152", "92", "38", "0.5"]),
    ] {
        assert!(set_color_format(&mut s, format));
        let stop = &stops(&s).unwrap()[0];
        let values: Vec<_> = format.fields(0).map(|f| field_value(f, stop)).collect();
        assert_eq!(values, expected, "{format:?}");
        assert_eq!(stop.color, "#08bb6880");
        assert_eq!(s.document_revision(), revision);
        assert_eq!(s.history.past.len(), 1);
    }
    assert!(!commit_field(&mut s, F::Hue(0), "152.0"));
    assert!(!commit_field(&mut s, F::PickerHex(0), "#fc0024"));
    assert!(!commit_field(&mut s, F::Lightness(1), "100"));
    assert!(s.undo());
    assert_eq!(stops(&s).unwrap()[0].color, "#08bb68");
}

#[test]
fn stop_color_formats_commit_only_the_intended_channels_once() {
    use GradientField as F;
    use StopColorFormat as Mode;

    for (mode, field, text, expected) in [
        (Mode::Rgba, F::Red(0), "64", "#40bb6880"),
        (Mode::Hex, F::PickerHex(0), "FF8426", "#ff842680"),
        (Mode::Hex, F::PickerHex(0), "#11223340", "#11223340"),
        (Mode::Css, F::Css(0), "rgb(200, 60, 50)", "#c83c3280"),
        (Mode::Css, F::Css(0), "rgba(32, 96, 224, .25)", "#2060e040"),
        (Mode::Css, F::Css(0), "rgba(32, 96, 224, 1)", "#2060e0"),
        (Mode::Hsl, F::Hue(0), "180", "#08bbbb80"),
        (Mode::Hsl, F::Alpha(0), "0.625", "#08bb689f"),
    ] {
        let mut s = fixture();
        assert!(commit_field(&mut s, F::Opacity(0), "50"));
        s.ui.gradient_inspector.as_mut().unwrap().nested_stop = Some(0);
        assert!(set_color_format(&mut s, mode));
        assert!(commit_field(&mut s, field, text), "{text}");
        let raw = stops(&s).unwrap();
        assert_eq!(raw[0].color, expected, "{text}");
        assert_eq!(raw[1].color, "#d92bfc", "{text}");
        assert_eq!(s.history.past.len(), 2);
        assert!(s.undo());
        assert_eq!(stops(&s).unwrap()[0].color, "#08bb6880");
        assert_eq!(s.selection.anchor, NodeId::new("gradient"));
    }
}

#[test]
fn stop_color_formats_reject_invalid_drafts_and_persist_real_edits_cold() {
    use GradientField as F;
    use StopColorFormat as Mode;

    let mut s = fixture();
    s.ui.gradient_inspector.as_mut().unwrap().nested_stop = Some(0);
    let revision = s.document_revision();
    for (mode, field, text) in [
        (Mode::Hex, F::PickerHex(0), "11223"),
        (Mode::Hex, F::PickerHex(0), "not-hex"),
        (Mode::Css, F::Css(0), "notacolor"),
        (Mode::Css, F::Css(0), "rgba(1, 2, 3, NaN)"),
        (Mode::Hsl, F::Hue(0), "NaN"),
        (Mode::Hsl, F::Lightness(0), "invalid"),
    ] {
        set_color_format(&mut s, mode);
        assert!(!commit_field(&mut s, field, text), "{text}");
        assert_eq!(s.document_revision(), revision);
        assert!(s.history.past.is_empty());
    }
    set_color_format(&mut s, Mode::Css);
    assert!(commit_field(&mut s, F::Css(0), "rgba(8, 187, 104, .5)"));
    let raw = serde_json::to_string(&s.doc).unwrap();
    assert!(!raw.contains("color_format"));
    let doc = jian_ops_schema::load_str(&raw).unwrap().value;
    let mut cold = EditorState::from_document(doc);
    cold.set_single_selection(NodeId::new("gradient"));
    assert_eq!(stops(&cold).unwrap(), stops(&s).unwrap());
    assert_eq!(stops(&cold).unwrap()[0].color, "#08bb6880");
    s.set_single_selection(NodeId::new("other"));
    assert!(!commit_field(&mut s, F::Css(0), "red"));
    assert!(!set_color_format(&mut s, Mode::Hex));
}

#[test]
fn primary_linear_loses_edit_ownership_when_inspector_folds() {
    use crate::editor_ui_state::inspector_presentation::InspectorPresentation;

    for expected in [InspectorPresentation::Header, InspectorPresentation::Hidden] {
        let mut s = fixture();
        s.editor_ui.sidebar_open = true;
        s.sync_inspector_viewport(1100.0);
        let original = stops(&s).unwrap().to_vec();
        let revision = s.document_revision();
        assert!(begin_drag(&mut s, GradientDragKind::Position, 0));
        assert!(update_drag(&mut s, 0.25, 0.0));
        let field = GradientField::Hex(0);
        s.ui.property_focus = Some(PropertyFocus::LinearGradient(field));
        s.ui.property_input_draft = "FFFFFF".into();

        match expected {
            InspectorPresentation::Header => s.toggle_inspector_disclosure(1100.0),
            InspectorPresentation::Hidden => s.sync_inspector_viewport(760.0),
            InspectorPresentation::Full => unreachable!(),
        }
        assert_eq!(s.inspector_presentation(), expected);
        assert!(s.ui.property_focus.is_none() && s.ui.property_input_draft.is_empty());
        assert!(session(&s).is_none());
        assert!(!commit_field(&mut s, field, "FFFFFF"));
        assert!(close(&mut s));
        assert_eq!(stops(&s).unwrap(), original.as_slice());
        assert_eq!(s.document_revision(), revision);
        assert!(s.history.past.is_empty());
    }
}
