//! Browser paint order and page background import.

use super::*;

/// The avatar-stack idiom: static flex items overlapped by a negative margin
/// and ordered by `z-index` alone. CSS honours `z-index` on a flex item, so
/// the first one declared paints on top.
#[test]
fn z_index_on_static_flex_items_is_honoured() {
    let json = r#"{
      "version": 1,
      "root": {
        "kind": "element", "tag": "div",
        "rect": { "x": 0, "y": 0, "w": 100, "h": 40 },
        "styles": { "display": "flex" },
        "children": [
          { "kind": "element", "tag": "span",
            "rect": { "x": 0, "y": 0, "w": 40, "h": 40 },
            "styles": { "z-index": "3" }, "children": [] },
          { "kind": "element", "tag": "b",
            "rect": { "x": 28, "y": 0, "w": 40, "h": 40 },
            "styles": { "z-index": "2" }, "children": [] },
          { "kind": "element", "tag": "i",
            "rect": { "x": 56, "y": 0, "w": 40, "h": 40 },
            "styles": { "z-index": "1" }, "children": [] }
        ]
      }
    }"#;
    let result = import_snapshot(json, &HtmlImportOptions::default());
    let PenNode::Frame(root) = &result.nodes[0] else {
        panic!()
    };
    let names: Vec<_> = root
        .children
        .as_ref()
        .unwrap()
        .iter()
        .map(|node| match node {
            PenNode::Frame(frame) => frame.base.name.clone().unwrap_or_default(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(names, ["span", "b", "i"], "z-index orders flex items");
    // The very same children under a block parent keep document order,
    // because there a static box's z-index is inert.
    let block = json.replace("\"display\": \"flex\"", "\"position\": \"static\"");
    let result = import_snapshot(&block, &HtmlImportOptions::default());
    let PenNode::Frame(root) = &result.nodes[0] else {
        panic!()
    };
    let names: Vec<_> = root
        .children
        .as_ref()
        .unwrap()
        .iter()
        .map(|node| match node {
            PenNode::Frame(frame) => frame.base.name.clone().unwrap_or_default(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(names, ["i", "b", "span"]);
}

/// The page's own backdrop travels with the capture, so an element pick out
/// of a dark-theme page does not land on a white canvas.
#[test]
fn page_background_fills_the_root_frame() {
    let json = r#"{
      "version": 1,
      "background": "rgb(13, 17, 23)",
      "root": {
        "kind": "element", "tag": "table",
        "rect": { "x": 0, "y": 0, "w": 100, "h": 100 },
        "children": []
      }
    }"#;
    let result = import_snapshot(json, &HtmlImportOptions::default());
    let PenNode::Frame(root) = &result.nodes[0] else {
        panic!()
    };
    assert!(matches!(
        root.container.fill.as_deref(),
        Some([jian_ops_schema::style::PenFill::Solid(body)]) if body.color == "#0d1117"
    ));
}
