use jian_ops_schema::style::{GradientStop, PenFill, RadialGradientBody};

use super::*;
use crate::test_support::state_with;

const FIXTURE: &str = include_str!("../../../../docs/testing/r258-svg-complex/complex-paint.svg");

fn radial<'a>(node: &'a PenNode, name: &str) -> &'a RadialGradientBody {
    let child = node
        .children()
        .unwrap()
        .iter()
        .find(|node| node.base().name.as_deref() == Some(name))
        .unwrap();
    let [PenFill::RadialGradient(body)] = crate::fills::node_fills(child).unwrap().as_slice()
    else {
        panic!("{name} has no editable radial fill");
    };
    body
}

fn near([x, y]: [f64; 2], [a, b]: [f64; 2]) {
    assert!(
        (x - a).abs() < 1e-6 && (y - b).abs() < 1e-6,
        "{x},{y} != {a},{b}"
    );
}

#[test]
fn named_svg_radial_fills_keep_independent_axes_and_round_trip() {
    let mut state = state_with(Vec::new());
    let mut next = 1;
    assert_eq!(
        state.import_svg_named(
            &mut next,
            FIXTURE,
            (290.0, -200.0),
            Some("complex-paint.svg")
        ),
        9
    );
    let root = &state.active_children()[0];
    assert_eq!(root.base().x, Some(290.0));
    assert_eq!(root.base().y, Some(-200.0));
    let uniform = radial(root, "radial-square");
    let geometry = uniform.box_geometry.unwrap();
    near(geometry.center, [0.5, 0.5]);
    near(geometry.axes[0], [0.5, 0.0]);
    near(geometry.axes[1], [0.0, 0.5]);
    let focused = radial(root, "radial-focused");
    let geometry = focused.box_geometry.unwrap();
    near(geometry.center, [0.58, 0.52]);
    near(geometry.axes[0], [0.48, 0.0]);
    near(geometry.axes[1], [0.0, 0.48]);

    let rotated = radial(root, "radial-rotated");
    let geometry = rotated.box_geometry.unwrap();
    let (sin, cos) = 28_f64.to_radians().sin_cos();
    near(geometry.center, [0.5, 0.5]);
    near(geometry.axes[0], [0.5 * cos, 0.5 * sin]);
    near(geometry.axes[1], [-0.3 * sin, 0.3 * cos]);
    assert_eq!(
        rotated.stops,
        [
            GradientStop {
                offset: 0.0,
                color: "#fc5279".into()
            },
            GradientStop {
                offset: 1.0,
                color: "#2536b1".into()
            },
        ]
    );
    assert_eq!(rotated.stops, uniform.stops);
    let serialized = serde_json::to_string(root).unwrap();
    assert!(serialized.contains("\"boxGeometry\""));
    let reopened: PenNode = serde_json::from_str(&serialized).unwrap();
    assert_eq!(
        radial(&reopened, "radial-rotated").box_geometry,
        Some(geometry)
    );
    assert!(state.undo());
    assert!(state.active_children().is_empty());
    assert!(state.redo());
    assert_eq!(
        radial(&state.active_children()[0], "radial-rotated").box_geometry,
        Some(geometry)
    );
}

#[test]
fn user_space_percent_uses_normalized_diagonal_and_local_fallbacks_stay_bounded() {
    let svg = r##"<svg width="120" height="160"><defs>
        <radialGradient id="a" gradientUnits="userSpaceOnUse" r="25%" cx="20" cy="40">
            <stop offset="0" stop-color="#fc5279"/><stop offset="1" stop-color="#2536b1"/>
        </radialGradient>
        <radialGradient id="zero" href="#a" r="0"/>
        <radialGradient id="cycle" href="#cycle"/>
    </defs>
    <rect id="effective" x="10" y="10" width="20" height="40" fill="url(#a)"/>
    <rect id="last" width="20" height="40" fill="url(#zero)"/>
    <rect id="loop" width="20" height="40" fill="url(#cycle) #353535"/>
    <rect id="external" width="20" height="40" fill="url(https://example.invalid/paint) #fefefe"/>
    </svg>"##;
    let mut state = state_with(Vec::new());
    let mut next = 1;
    assert_eq!(
        state.import_svg_named(&mut next, svg, (17., 31.), Some("test.svg")),
        4
    );
    let root = &state.active_children()[0];
    let field = radial(root, "effective").box_geometry.unwrap();
    let radius = 50.0 / std::f64::consts::SQRT_2;
    near(field.center, [0.5, 0.75]);
    near(field.axes[0], [radius / 20.0, 0.0]);
    near(field.axes[1], [0.0, radius / 40.0]);
    for (name, hex) in [
        ("last", "#2536b1"),
        ("loop", "#353535"),
        ("external", "#fefefe"),
    ] {
        let child = root
            .children()
            .unwrap()
            .iter()
            .find(|child| child.base().name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(
            crate::fills::node_fills(child).unwrap().as_slice(),
            &[solid_fill(hex)]
        );
    }
}
