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
