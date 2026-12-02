use super::*;
use crate::test_support::state_with;
use jian_ops_schema::style::{StrokeCap, StrokeJoin};

const REFERENCE: &str = include_str!("../../../../docs/testing/r258-svg-complex/complex-paint.svg");

fn child<'a>(frame: &'a PenNode, name: &str) -> &'a PenNode {
    frame
        .children()
        .unwrap()
        .iter()
        .find(|node| node.base().name.as_deref() == Some(name))
        .unwrap()
}

fn stroke<'a>(frame: &'a PenNode, name: &str) -> &'a PenStroke {
    match child(frame, name) {
        PenNode::Path(path) => path.stroke.as_ref().unwrap(),
        PenNode::Rectangle(rect) => rect.container.stroke.as_ref().unwrap(),
        PenNode::Ellipse(ellipse) => ellipse.stroke.as_ref().unwrap(),
        _ => panic!("expected an editable vector"),
    }
}

#[test]
fn measured_rounded_dashes_keep_editable_state_and_separate_file_import_profiles() {
    for (placement, phase) in [
        (SvgLinearPlacement::PenEndpoints, None),
        (SvgLinearPlacement::SvgAppearance, Some(3.0)),
    ] {
        let mut state = state_with(Vec::new());
        let count = state.import_svg_named_with_placement(
            &mut 1,
            REFERENCE,
            (51.0, 73.0),
            Some("reference.svg"),
            placement,
        );
        assert_eq!(count, 9);
        let root = &state.active_children()[0];
        let original = stroke(root, "inherited-dash").clone();
        assert_eq!(original.thickness, StrokeThickness::Uniform(8.0));
        assert_eq!(original.cap, Some(StrokeCap::Round));
        assert_eq!(original.join, Some(StrokeJoin::Bevel));
        assert_eq!(original.dash_pattern.as_deref(), Some(&[12.0, 10.0][..]));
        assert_eq!(original.dash_offset, phase);
        assert_eq!(original.fill, Some(vec![solid_fill("#f24919")]));
        assert!(matches!(child(root, "inherited-dash"), PenNode::Path(_)));
        let document: PenNode =
            serde_json::from_value(serde_json::to_value(root).unwrap()).unwrap();
        assert_eq!(stroke(&document, "inherited-dash"), &original);
        assert!(state.undo());
        assert!(state.active_children().is_empty());
        assert!(state.redo());
        assert_eq!(
            stroke(&state.active_children()[0], "inherited-dash"),
            &original
        );
    }
}

#[test]
fn viewport_units_and_transforms_keep_rectangles_editable_and_invalid_dashes_inherit() {
    let input = r#"<svg width="200" height="200" viewBox="0 0 100 100">
      <g stroke="rebeccapurple" stroke-width="2px" stroke-opacity="60%"
         stroke-dasharray="3%, 1px 4" stroke-dashoffset="-1%" stroke-linecap="square">
        <rect id="box" width="30" height="40" transform="translate(5 4) scale(2)"
           stroke-dasharray="-1,4"/>
        <circle id="solid" cx="70" cy="70" r="10" style="stroke-dasharray:none"/>
        <line id="zero-cycle" x2="30" stroke-dasharray="0 0"/>
        <path id="override" d="M0 4 L5 4" style="stroke-dasharray:2px 4;stroke-linecap:butt"/>
      </g></svg>"#;
    let mut state = state_with(Vec::new());
    assert_eq!(
        state.import_svg_named(&mut 1, input, (0.0, 0.0), Some("pattern.svg")),
        4
    );
    let root = &state.active_children()[0];
    assert!(matches!(child(root, "box"), PenNode::Rectangle(_)));
    let styled = stroke(root, "box");
    assert_eq!(styled.thickness, StrokeThickness::Uniform(8.0));
    assert_eq!(styled.dash_pattern.as_deref(), Some(&[12.0, 4.0, 16.0][..]));
    assert_eq!(styled.dash_offset, Some(-4.0));
    assert_eq!(styled.cap, Some(StrokeCap::Square));
    let Some([PenFill::Solid(paint)]) = styled.fill.as_deref() else {
        panic!("expected editable solid stroke");
    };
    assert_eq!(paint.color, "#663399");
    assert_eq!(paint.opacity, Some(0.6));
    assert_eq!(stroke(root, "solid").dash_pattern, None);
    assert_eq!(stroke(root, "zero-cycle").dash_pattern, None);
    let overridden = stroke(root, "override");
    assert_eq!(overridden.dash_pattern.as_deref(), Some(&[4.0, 8.0][..]));
    assert_eq!(overridden.cap, Some(StrokeCap::None));
}
