use super::*;
use crate::fills::{node_fills, node_stroke_fills, node_stroke_width};
use crate::geometry::own_bounds;
use crate::test_support::state_with;
use jian_ops_schema::node::NumberOrExpression;

fn named<'a>(root: &'a PenNode, name: &str) -> &'a PenNode {
    fn find<'a>(node: &'a PenNode, name: &str) -> Option<&'a PenNode> {
        if node.base().name.as_deref() == Some(name) {
            return Some(node);
        }
        node.children()?.iter().find_map(|child| find(child, name))
    }
    find(root, name).unwrap_or_else(|| panic!("missing editable SVG node {name}"))
}

fn solid(fills: &[PenFill]) -> &SolidFillBody {
    let [PenFill::Solid(body)] = fills else {
        panic!("expected editable solid fill, got {fills:?}");
    };
    body
}

fn fill(node: &PenNode) -> &SolidFillBody {
    solid(node_fills(node).unwrap().as_slice())
}

#[test]
fn selector_lists_and_cascade_resolve_into_editable_paint() {
    let svg = r##"<svg width="100" height="100">
      <style type="text/css">
        /* Base paint applies to paths, independently of their fill. */
        path { stroke: rgb(100, 25, 230); stroke-width: 4px; }
        .ink, rect.swatch { fill: #dd651f; }
        #chosen { fill: #45a123; }
        path.ink.special { fill: #663399; }
        .combo, #list-id { fill: #de8831; }
        .combo { fill: #346acd; }
        .priority { fill: #414244 ! important; fill: red; }
        .late { fill: #121212; }
      </style>
      <path id="presentation" class="ink" fill="#111111" d="M0 0h5v5z"/>
      <rect id="list-rect" class="swatch" fill="#111111" width="8" height="8"/>
      <path id="chosen" class="ink special" d="M0 0h5v5z"/>
      <path id="compound" class="special ink" d="M0 0h5v5z"/>
      <path id="list-class" class="combo" d="M0 0h5v5z"/>
      <path id="list-id" class="combo" d="M0 0h5v5z"/>
      <path id="inline" class="ink" d="M0 0h5v5z"
            style="fill: blue; FILL: rgb(74 156 205); fill: var(--unset); stroke-width: 2"/>
      <path id="sheet-important" class="priority" style="fill: blue" d="M0 0h5v5z"/>
      <path id="inline-important" class="priority" style="fill: #456!important; fill: red"
            d="M0 0h5v5z"/>
      <path id="case-sensitive" class="INK" fill="#bebebe" d="M0 0h5v5z"/>
      <path id="late" class="late" d="M0 0h5v5z"/>
      <defs><style media="all">.late { fill: #1864dd; }</style></defs>
    </svg>"##;
    let mut state = state_with(Vec::new());
    assert_eq!(state.import_svg(&mut 1, svg, (0.0, 0.0)), 11);
    let root = &state.active_children()[0];
    for (id, expected_hex) in [
        ("presentation", "#dd651f"),
        ("list-rect", "#dd651f"),
        ("chosen", "#45a123"),
        ("compound", "#663399"),
        ("list-class", "#346acd"),
        ("list-id", "#de8831"),
        ("inline", "#4a9ccd"),
        ("sheet-important", "#414244"),
        ("inline-important", "#445566"),
        ("case-sensitive", "#bebebe"),
        ("late", "#1864dd"),
    ] {
        assert_eq!(fill(named(root, id)).color, expected_hex, "{id}");
    }
    let path = named(root, "presentation");
    assert_eq!(solid(node_stroke_fills(path).unwrap()).color, "#6419e6");
    assert_eq!(node_stroke_width(path), Some(4.0));
    assert_eq!(node_stroke_width(named(root, "inline")), Some(2.0));
    assert!(node_stroke_width(named(root, "list-rect")).is_none());
}

#[test]
fn root_and_group_css_inherit_through_the_existing_paint_and_gradient_paths() {
    let svg = r##"<svg width="100" height="100" fill="#111">
      <style>
        svg { fill: #167257; }
        g.layer {
          fill: #ff9a13 !important; fill-rule: evenodd; fill-opacity: 37.5%; opacity: 75%;
          stroke: #1290eb; stroke-width: 3%; stroke-opacity: 42%;
        }
        .gradient { fill: url("#ink") #111; }
        stop.base { stop-color: rgb(98, 64, 11); stop-opacity: 50%; }
      </style>
      <defs>
        <linearGradient id="ink">
          <stop class="base" offset="0" stop-color="red"/>
          <stop offset="1" stop-color="blue"/>
        </linearGradient>
      </defs>
      <path id="from-root" d="M0 0h8v8z"/>
      <g id="brush" class="layer">
        <g><path id="from-group" d="M0 0h8v8z"/></g>
        <path id="override" fill="#050607" stroke="none" d="M0 0h8v8z"/>
        <path id="gradient-target" class="gradient" d="M0 0h8v8z"/>
      </g>
    </svg>"##;
    let mut state = state_with(Vec::new());
    assert_eq!(
        state.import_svg_named(&mut 1, svg, (0.0, 0.0), Some("brush.svg")),
        2
    );
    let root = &state.active_children()[0];
    assert_eq!(fill(named(root, "from-root")).color, "#167257");
    let brush = named(root, "brush");
    assert!(matches!(brush, PenNode::Group(_)));
    assert_eq!(brush.base().opacity, Some(NumberOrExpression::Number(0.75)));
    let from_group = named(root, "from-group");
    let PenNode::Path(path) = from_group else {
        panic!("expected an editable path");
    };
    assert_eq!(path.fill_rule, Some(PathFillRule::Evenodd));
    assert_eq!(fill(from_group).color, "#ff9a13");
    assert_eq!(fill(from_group).opacity, Some(0.375));
    let stroke = solid(node_stroke_fills(from_group).unwrap());
    assert_eq!(stroke.color, "#1290eb");
    assert_eq!(stroke.opacity, Some(0.42));
    assert_eq!(node_stroke_width(from_group), Some(3.0));
    assert!(from_group.base().opacity.is_none());
    assert_eq!(fill(named(root, "override")).color, "#050607");
    assert!(node_stroke_width(named(root, "override")).is_none());

    let [PenFill::LinearGradient(gradient)] = node_fills(named(root, "gradient-target"))
        .unwrap()
        .as_slice()
    else {
        panic!("stylesheet fill did not use the editable paint server");
    };
    assert_eq!(gradient.opacity, Some(0.375));
    assert_eq!(gradient.stops[0].color, "#62400b80");
    assert_eq!(gradient.stops[1].color, "#0000ff");
}

#[test]
fn unsupported_css_and_external_sources_do_not_apply_or_disturb_the_next_rule() {
    let svg = r##"<?xml-stylesheet type="text/css" href="https://example.invalid/external.css"?>
    <!-- <svg><style>.base { fill: red; }</style></svg> -->
    <svg width="100" height="100">
      <style media="print">.base { fill: red; }</style>
      <style type="text/plain">.base { fill: red; }</style>
      <foreignObject><style>.base { fill: red; }</style></foreignObject>
      <g>
        <![CDATA[<style>.base { fill: red; }</style>]]>
        <style><![CDATA[
          /* .base { fill: red; } </g> */
          @import url("https://example.invalid/a;b{c}.css") screen;
          @keyframes travel { from { fill: red; } to { fill: blue; } }
          @media all { .base { fill: red; } }
          g > .base, .base:hover, :is(.other, .base) { fill: red; }
          .base {
            animation: travel 1s infinite; transform: translate(50);
            width: 90; display: none; background: url(https://example.invalid/image.png);
            --other: "{ fill: red; }";
          }
          .fallback {
            fill: url("https://example.invalid/ink)a;b{c}.svg#ink") rgb(1, 2, 3);
            stroke: url(https://example.invalid/ink.svg#ink);
          }
          .external { fill: url(https://example.invalid/ink.svg#ink); }
        ]]>
          <!-- .base { fill: red; } -->
          g > rect, .after { fill: #db5521; }
        </style>
        <rect id="unaffected" class="base" x="3" y="5" width="8" height="8" fill="#112233">
          <animate attributeName="fill" to="red" dur="1s"/>
        </rect>
        <path id="with-fallback" class="fallback" d="M0 0h8v8z"/>
        <path id="external-only" class="external" d="M0 0h8v8z"/>
        <path id="next-rule" class="after" style="transform: translate(4 2)" d="M0 0h8v8z"/>
        <path id="hidden" class="after" style="display: none" d="M0 0h8v8z"/>
      </g>
    </svg>
    <!-- <svg><style>.base { fill: red; }</style></svg> -->"##;
    let mut state = state_with(Vec::new());
    assert_eq!(
        state.import_svg_named(&mut 1, svg, (0.0, 0.0), Some("static.svg")),
        4
    );
    let root = &state.active_children()[0];
    let unaffected = named(root, "unaffected");
    let bounds = own_bounds(unaffected);
    assert_eq!([bounds.x, bounds.y, bounds.w, bounds.h], [3., 5., 8., 8.]);
    assert_eq!(fill(unaffected).color, "#112233");
    let fallback = named(root, "with-fallback");
    assert_eq!(fill(fallback).color, "#010203");
    assert!(node_stroke_width(fallback).is_none());
    assert!(node_fills(named(root, "external-only")).is_none());
    let next = named(root, "next-rule");
    assert_eq!(fill(next).color, "#db5521");
    assert_eq!([own_bounds(next).x, own_bounds(next).y], [4., 2.]);
}

#[test]
fn stroke_pattern_declarations_share_the_effective_attribute_seam() {
    let mut stylesheet = stylesheet::Stylesheet::default();
    let mut tree = parse_svg_tree(
        r#"<g class="brush" stroke-linecap="butt"
              style="stroke-dashoffset: 3; stroke-linecap: unknown !important"/>
           <style>.brush {
               stroke-linecap: round; stroke-linejoin: bevel;
               stroke-dasharray: 12 10; stroke-dasharray: 12 -10 !important;
               stroke-dashoffset: 4;
           }</style>"#,
        64,
        &mut stylesheet,
    )
    .unwrap();
    stylesheet.apply_tree(&mut tree);
    let el = &tree[0];
    assert_eq!(el.attr("stroke-linecap"), Some("round"));
    assert_eq!(el.attr("stroke-linejoin"), Some("bevel"));
    assert_eq!(el.attr("stroke-dasharray"), Some("12 10"));
    assert_eq!(el.attr("stroke-dashoffset"), Some("3"));
    assert!(el.attr("style").is_none());
}

#[test]
fn oversized_sheet_does_not_replace_presentation_paint() {
    let padding = " ".repeat(64 * 1024);
    let svg = format!(
        r##"<svg><style>{padding}.brush {{ fill: red; }}</style>
            <path id="brush" class="brush" fill="#123456" d="M0 0h8v8z"/></svg>"##,
    );
    let mut state = state_with(Vec::new());
    assert_eq!(state.import_svg(&mut 1, &svg, (0.0, 0.0)), 1);
    assert_eq!(
        fill(named(&state.active_children()[0], "brush")).color,
        "#123456"
    );
}

#[test]
fn r258_fixture_keeps_css_paint_editable_and_motion_at_its_base() {
    const SVG: &str = include_str!("../../../../docs/testing/r258-svg-complex/complex-paint.svg");
    let mut state = state_with(Vec::new());
    assert_eq!(
        state.import_svg_named(&mut 1, SVG, (290.0, -200.0), Some("complex-paint.svg")),
        9
    );
    let raw = serde_json::to_string(&state.active_children()[0]).unwrap();
    assert!(!raw.contains("css-paint") && !raw.contains("keyframes"));
    let reopened: PenNode = serde_json::from_str(&raw).unwrap();
    let painted = named(&reopened, "css-color");
    assert!(matches!(painted, PenNode::Path(_)));
    assert_eq!(fill(painted).color, "#dd651f");
    assert_eq!(solid(node_stroke_fills(painted).unwrap()).color, "#6419e6");
    assert_eq!(node_stroke_width(painted), Some(4.0));
    for (id, expected_x, expected_hex) in [
        ("smil-clock", 22., "#1487e3"),
        ("css-clock", 156., "#e7a20c"),
    ] {
        let clock = named(&reopened, id);
        let bounds = own_bounds(clock);
        assert_eq!(
            [bounds.x, bounds.y, bounds.w, bounds.h],
            [expected_x, 155., 20., 17.]
        );
        assert_eq!(fill(clock).color, expected_hex);
    }
}
