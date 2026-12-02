use std::collections::BTreeMap;

use glam::DVec2;
use jian_ops_schema::node::PenNode;
use jian_ops_schema::style::{LinearGradientBody, PenFill};
use jian_ops_schema::PenDocument;
use serde::Deserialize;
use serde_json::Value;

use super::*;
use crate::command::EditorCommand;
use crate::geometry::own_bounds;
use crate::test_support::{frame, state_with};

const R139: &str =
    include_str!("../../../../docs/testing/r139-svg-linear-import/linear-geometry.svg");
const ISOLATES: &str =
    include_str!("../../../../docs/testing/r140-affine-svg-reference/affine-isolates.svg");

#[derive(Deserialize)]
struct Reference {
    chromium: Chromium,
    comparison: BTreeMap<String, Geometry>,
}

#[derive(Deserialize)]
struct Chromium {
    gradients: BTreeMap<String, Stops>,
}

#[derive(Deserialize)]
struct Stops {
    stops: Vec<(f32, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Geometry {
    chromium_box: [f64; 4],
    pen_box: [f64; 4],
    svg_geometric_ends_css: [[f64; 2]; 2],
    svg_paint_equivalent_box_line: [[f64; 2]; 2],
    pen_ends_css: [[f64; 2]; 2],
}

fn near<const N: usize>(actual: [f64; N], expected: [f64; N], tolerance: f64) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (*a - b).abs() <= tolerance),
        "{actual:?} differs from {expected:?} beyond {tolerance}"
    );
}

fn starter() -> EditorState {
    let mut state = state_with(vec![frame(
        "n13",
        "Existing",
        8.0,
        9.0,
        100.0,
        90.0,
        vec![],
    )]);
    state.set_single_selection(NodeId::new("n13"));
    state
}

fn without_gradient_placement(mut doc: Value) -> Value {
    fn visit(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                if fields.get("type").and_then(Value::as_str) == Some("linear_gradient") {
                    fields.remove("angle");
                    fields.remove("boxGeometry");
                }
                fields.values_mut().for_each(visit);
            }
            Value::Array(values) => values.iter_mut().for_each(visit),
            _ => {}
        }
    }
    visit(&mut doc);
    doc
}

fn linear(node: &PenNode) -> &LinearGradientBody {
    let [PenFill::LinearGradient(body)] = crate::fills::node_fills(node).unwrap().as_slice() else {
        panic!("expected one editable Linear on {}", node.base().id);
    };
    body
}

fn box_line(body: &LinearGradientBody) -> [DVec2; 2] {
    let angle = body.angle.unwrap();
    assert!((0.0..360.0).contains(&angle));
    let (sin, cos) = angle.to_radians().sin_cos();
    let geometry = body.box_geometry.unwrap();
    let center = DVec2::from_array(geometry.center);
    let half = DVec2::new(sin, -cos) * geometry.length * 0.5;
    [center - half, center + half]
}

fn assert_fixture(
    svg: &str,
    name: &str,
    expected_count: usize,
    front_layers: [&str; 3],
    receipt: &str,
) {
    use SvgLinearPlacement::{PenEndpoints, SvgAppearance};

    let reference: Reference = serde_json::from_str(receipt).unwrap();
    let (x, y) = (245.0, 123.0);
    let mut standard = starter();
    let mut next = 1;
    assert_eq!(
        standard.import_svg_named_with_placement(&mut next, svg, (x, y), Some(name), SvgAppearance),
        expected_count
    );
    let mut standard_default = starter();
    let mut next_default = 1;
    assert_eq!(
        standard_default.import_svg_named(&mut next_default, svg, (x, y), Some(name)),
        expected_count
    );
    let standard_doc = serde_json::to_value(&standard.doc).unwrap();
    assert_eq!(
        serde_json::to_value(&standard_default.doc).unwrap(),
        standard_doc
    );
    assert_eq!(next, next_default);

    let mut allotted = starter();
    let mut allocator = SequentialIdAllocator::for_document(&allotted.doc, 1).unwrap();
    assert_eq!(
        allotted.import_svg_named_with_allocator(&mut allocator, svg, (x, y), Some(name)),
        Ok(expected_count)
    );
    assert_eq!(serde_json::to_value(&allotted.doc).unwrap(), standard_doc);
    assert_eq!(allocator.next_counter(), next);

    let mut pen = starter();
    let before = serde_json::to_value(&pen.doc).unwrap();
    let mut next_pen = 1;
    assert_eq!(
        pen.import_svg_named_with_placement(&mut next_pen, svg, (x, y), Some(name), PenEndpoints),
        expected_count
    );
    assert_eq!(next_pen, next);
    let pen_doc = serde_json::to_value(&pen.doc).unwrap();
    assert_ne!(
        standard_doc, pen_doc,
        "the affine fixture distinguishes the modes"
    );
    assert_eq!(
        without_gradient_placement(standard_doc),
        without_gradient_placement(pen_doc.clone()),
        "only gradient placement may change: keep IDs, stacking, geometry and stops"
    );

    for (state, placement) in [(&standard, SvgAppearance), (&pen, PenEndpoints)] {
        let roots = state.active_children();
        assert_eq!(roots.len(), 2);
        assert_eq!(roots[1].base().id, "n13");
        let PenNode::Frame(imported) = &roots[0] else {
            panic!("named viewport stays a Frame");
        };
        assert_eq!(imported.base.name.as_deref(), Some(name));
        assert_eq!(state.selection.anchor.as_str(), imported.base.id.as_str());
        let window = own_bounds(&roots[0]);
        assert_eq!(
            [window.x, window.y, window.w, window.h],
            [x, y, 230.0, 138.0]
        );
        let children = imported.children.as_deref().unwrap();
        assert_eq!(children.len(), expected_count);
        assert_eq!(
            children
                .iter()
                .take(3)
                .map(|n| n.base().name.as_deref().unwrap())
                .collect::<Vec<_>>(),
            front_layers
        );

        for (key, geometry) in &reference.comparison {
            let target = format!("{key}-path");
            let node = children
                .iter()
                .find(|n| n.base().name.as_deref() == Some(target.as_str()))
                .unwrap();
            assert!(matches!(node, PenNode::Path(_)));
            assert_eq!(node.base().rotation, None);
            let bounds = own_bounds(node);
            near(
                [bounds.x, bounds.y, bounds.w, bounds.h],
                geometry.chromium_box,
                0.001,
            );
            near(
                [bounds.x, bounds.y, bounds.w, bounds.h],
                geometry.pen_box,
                0.001,
            );
            let body = linear(node);
            let actual_stops = body
                .stops
                .iter()
                .map(|s| (s.offset, s.color.clone()))
                .collect::<Vec<_>>();
            assert_eq!(actual_stops, reference.chromium.gradients[key].stops);
            for (i, point) in box_line(body).into_iter().enumerate() {
                match placement {
                    SvgAppearance => {
                        near(
                            point.to_array(),
                            geometry.svg_paint_equivalent_box_line[i],
                            2e-6,
                        );
                    }
                    PenEndpoints => {
                        let css = [bounds.x + point.x * bounds.w, bounds.y + point.y * bounds.h];
                        near(css, geometry.svg_geometric_ends_css[i], 0.001);
                        // The observed Copy has a small transform precision residual.
                        near(css, geometry.pen_ends_css[i], 0.02);
                    }
                }
            }
        }
    }

    // Check the canonical JSON representation here. Actual save and text
    // parsing use the host's loader and are covered by the picker replay.
    let decoded: PenDocument = serde_json::from_value(pen_doc.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), pen_doc);
    assert!(pen.undo());
    assert_eq!(serde_json::to_value(&pen.doc).unwrap(), before);
    assert_eq!(pen.selection.anchor.as_str(), "n13");
    assert!(!pen.history.can_undo(), "one import is one history entry");
    assert!(pen.redo());
    assert_eq!(serde_json::to_value(&pen.doc).unwrap(), pen_doc);
}

#[test]
fn r139_exact_fixture_keeps_stops_and_has_two_explicit_projections() {
    assert_fixture(
        R139,
        "linear-geometry.svg",
        5,
        ["transformed-path", "diagonal-path", "outside-path"],
        include_str!("../../../../docs/testing/r140-affine-svg-reference/r139/receipt.json"),
    );
}

#[test]
fn r140_exact_isolates_keep_stops_and_distinguish_transform_sites() {
    assert_fixture(
        ISOLATES,
        "affine-isolates.svg",
        4,
        ["user-shape-path", "box-shape-path", "box-gradient-path"],
        include_str!("../../../../docs/testing/r140-affine-svg-reference/isolates/receipt.json"),
    );
}

#[test]
fn unnamed_and_command_import_keep_the_svg_scalar_field_at_the_caller_anchor() {
    let reference: Reference = serde_json::from_str(include_str!(
        "../../../../docs/testing/r140-affine-svg-reference/r139/receipt.json"
    ))
    .unwrap();
    let geometry = &reference.comparison["transformed"];
    let mut programmatic = state_with(vec![]);
    assert_eq!(programmatic.import_svg(&mut 1, R139, (37.0, 73.0)), 5);
    let mut command = state_with(vec![]);
    assert!(command.apply(EditorCommand::ImportSvg {
        svg: R139.into(),
        x: 37,
        y: 73,
        target_parent: NodeId::NONE,
        page_id: None,
    }));
    for state in [&programmatic, &command] {
        let PenNode::Group(group) = &state.active_children()[0] else {
            panic!("unnamed imports retain the existing Group layout");
        };
        let path = group
            .children
            .as_ref()
            .unwrap()
            .iter()
            .find(|node| node.base().name.as_deref() == Some("transformed-path"))
            .unwrap();
        let bounds = own_bounds(path);
        let [x, y, w, h] = geometry.chromium_box;
        near(
            [bounds.x, bounds.y, bounds.w, bounds.h],
            [x + 37.0, y + 73.0, w, h],
            0.001,
        );
        for (i, endpoint) in box_line(linear(path)).into_iter().enumerate() {
            near(
                endpoint.to_array(),
                geometry.svg_paint_equivalent_box_line[i],
                2e-6,
            );
        }
    }
}

#[test]
fn degenerate_or_unsupported_paints_do_not_follow_external_sources() {
    let svg = r##"<svg width="160" height="24"><defs>
        <linearGradient id="point" x1=".25" x2=".25">
          <stop offset="0" stop-color="#1641e9"/><stop offset="1" stop-color="#16bb6e"/>
        </linearGradient>
        <linearGradient id="singular" gradientTransform="scale(0 1)">
          <stop offset="0" stop-color="#1641e9"/><stop offset="1" stop-color="#16bb6e"/>
        </linearGradient>
        <linearGradient id="overflow" gradientTransform="scale(1e200)">
          <stop offset="0" stop-color="#1641e9"/><stop offset="1" stop-color="#16bb6e"/>
        </linearGradient>
        <linearGradient id="repeat" spreadMethod="repeat">
          <stop offset="0" stop-color="#1641e9"/><stop offset="1" stop-color="#16bb6e"/>
        </linearGradient>
        <linearGradient id="foreign" href="https://example.invalid/source.svg#gradient"/>
        </defs>
        <path id="coincident" d="M0 0H16V16H0Z" fill="url(#point) #ff00ae"/>
        <path id="singular-axis" d="M20 0H36V16H20Z" fill="url(#singular) #ff00ae"/>
        <path id="overflowing-axis" d="M40 0H56V16H40Z" fill="url(#overflow) #ff00ae"/>
        <path id="repeated" d="M60 0H76V16H60Z" fill="url(#repeat) #ff00ae"/>
        <path id="external-href" d="M80 0H96V16H80Z" fill="url(#foreign) #ff00ae"/>
        <path id="external-url" d="M100 0H116V16H100Z" fill="url(https://example.invalid/a.svg#gradient) #ff00ae"/>
        </svg>"##;
    for placement in [
        SvgLinearPlacement::SvgAppearance,
        SvgLinearPlacement::PenEndpoints,
    ] {
        let mut state = state_with(vec![]);
        assert_eq!(
            state.import_svg_named_with_placement(
                &mut 1,
                svg,
                (0.0, 0.0),
                Some("guard.svg"),
                placement
            ),
            6
        );
        for node in state.active_children()[0].children().unwrap() {
            let [PenFill::Solid(body)] = crate::fills::node_fills(node).unwrap().as_slice() else {
                panic!("{} should use a solid fallback", node.base().id);
            };
            let expected = if node.base().name.as_deref() == Some("coincident") {
                "#16bb6e" // Zero-length SVG Linear uses the last stop.
            } else {
                "#ff00ae" // Existing authored fallback, not an external fetch.
            };
            assert_eq!(body.color.as_str(), expected);
        }
    }
}
