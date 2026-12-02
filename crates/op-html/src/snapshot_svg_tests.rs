use jian_ops_schema::node::base::NumberOrExpression;
use op_editor_core::PenNodeExt;
use serde_json::json;

use super::*;

const SVG: &str = r##"<svg width="620" height="150" viewBox="0 0 124 30">
  <defs><linearGradient id="captured"><stop offset="0" stop-color="#046047"/>
  <stop offset="1" stop-color="#80e3c3"/></linearGradient></defs>
  <rect x="2" y="3" width="120" height="24" fill="url(#captured)"/>
  <path d="M12 14L68 14" fill="none" stroke="#941760" stroke-width="2"
    stroke-linecap="round"/>
</svg>"##;

fn capture(children: Value) -> HtmlImportResult {
    let payload = json!({
        "version": 1,
        "root": {
            "kind": "element", "tag": "body",
            "rect": {"x": 100, "y": 200, "w": 700, "h": 900},
            "children": children,
        },
    });
    import_snapshot(&payload.to_string(), &HtmlImportOptions::default())
}

#[test]
fn live_svg_retains_its_css_viewport_geometry_and_editable_paint() {
    let vector = |y| {
        json!({
            "kind": "image", "tag": "svg", "svgCapture": "vector", "svgClip": false,
            "svgMarkup": SVG, "styles": {"opacity": "0.5"},
            "rect": {"x": 110, "y": y, "w": 620, "h": 150}
        })
    };
    let result = capture(json!([vector(250), vector(430)]));
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let root = &result.nodes[0];
    let mut ids = BTreeSet::from([root.base().id.as_str()]);
    let children = root.children().unwrap();
    assert_eq!(children.len(), 2);
    for (node, y) in children.iter().zip([230.0, 50.0]) {
        let PenNode::Frame(svg) = node else {
            panic!("the SVG viewport is editable");
        };
        assert!(ids.insert(svg.base.id.as_str()));
        assert_eq!(svg.base.x, Some(10.0));
        assert_eq!(svg.base.y, Some(y));
        assert_eq!(svg.base.opacity, Some(NumberOrExpression::Number(0.5)));
        assert_eq!(svg.container.width, Some(SizingBehavior::Number(620.0)));
        assert_eq!(svg.container.height, Some(SizingBehavior::Number(150.0)));
        assert_eq!(svg.container.clip_content, Some(false));
        let leaves = svg.children.as_ref().unwrap();
        assert_eq!(leaves.len(), 2);
        assert!(leaves
            .iter()
            .all(|child| ids.insert(child.base().id.as_str())));
        let PenNode::Path(path) = &leaves[0] else {
            panic!("the editable stroked path stays frontmost");
        };
        assert!(path.stroke.is_some());
        let PenNode::Rectangle(rect) = &leaves[1] else {
            panic!("the box stays parametric");
        };
        assert!(matches!(
            rect.container.fill.as_deref(),
            Some([PenFill::LinearGradient(_)])
        ));
    }
}

#[test]
fn browser_crop_is_labeled_and_invalid_or_uncaptured_svg_is_not_a_placeholder() {
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADElEQVR42mP4z8DwHwAFgAI/ScLttAAAAABJRU5ErkJggg==";
    let image = |capture, src| {
        json!({
            "kind": "image", "tag": "svg", "svgCapture": capture,
            "src": src, "styles": {"opacity": "0.5"},
            "rect": {"x": 110, "y": 240, "w": 90, "h": 70}
        })
    };
    let result = capture(json!([
        image("unavailable", png),
        image(
            "rasterized",
            "https://example.test/should-not-be-loaded.svg"
        ),
        image("vector", png),
        image("rasterized", png),
    ]));
    let children = result.nodes[0].children().unwrap();
    assert_eq!(children.len(), 1);
    let PenNode::Image(image) = &children[0] else {
        panic!("this SVG has only a raster representation");
    };
    assert_eq!(image.base.name.as_deref(), Some("SVG (raster capture)"));
    assert_eq!(image.src.as_str(), png);
    assert_eq!(image.base.opacity, None, "opacity is already baked");
    assert_eq!(image.base.x, Some(10.0));
    assert_eq!(image.base.y, Some(40.0));
    assert_eq!(
        result
            .diagnostics
            .iter()
            .map(ImportWarning::code)
            .collect::<Vec<_>>(),
        ["snapshot.svg_unavailable", "snapshot.svg_rasterized"]
    );
}

#[test]
fn live_svg_with_minified_arc_flags_survives_as_a_colored_path() {
    let asset = r##"<svg width="16" height="16" viewBox="0 0 24 24">
        <path fill="#d97757" d="M5 10a4 4 0 0110 0 4 4 0 01-10 0z"/>
    </svg>"##;
    let result = capture(json!([{
        "kind":"image", "tag":"svg", "svgCapture":"vector", "svgMarkup":asset,
        "rect":{"x":120,"y":220,"w":16,"h":16}
    }]));
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let frame = &result.nodes[0].children().unwrap()[0];
    assert!(matches!(frame, PenNode::Frame(_)));
    let PenNode::Path(path) = &frame.children().unwrap()[0] else {
        panic!("compact arc must be editable");
    };
    assert!(
        matches!(path.fill.as_deref(), Some([PenFill::Solid(paint)]) if paint.color == "#d97757")
    );
}
