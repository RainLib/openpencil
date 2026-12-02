use super::*;
use serde_json::json;

#[test]
fn layout_only_tree_keeps_canonical_rects_including_fractional_and_flow_children() {
    let root: PenNode = serde_json::from_value(json!({
        "type":"frame", "id":"root", "x":-83.2, "y":12.25,
        "width":600, "height":500, "layout":"none",
        "children":[
            { "id":"clip", "type":"frame", "layout":"none", "clipContent":true,
              "x":-14.49, "y":3.5, "width":340.25, "height":200.47,
              "children":[
                { "id":"vector", "type":"path", "x":0.2, "y":7.25, "width":10.99,
                  "height":85.33, "d":"M0 0L9 72L0 85Z" },
                { "id":"free-text", "type":"text", "x":8.5, "y":33.24,
                  "content":"free form", "fontSize":19, "textGrowth":"auto" }
              ] },
            { "id":"stack", "type":"frame", "x":300, "y":220, "layout":"vertical",
              "padding":[8,12], "gap":4, "width":280, "height":"fit_content",
              "children":[
                { "id":"flow-text", "type":"text", "content":"A row with calculated wrapping",
                  "fontSize":16, "width":83, "textGrowth":"fixed-width" },
                { "id":"container", "type":"rectangle", "width":240, "height":80,
                  "children":[{ "id":"descendant", "type":"ellipse", "x":2.75, "y":-0.5,
                                "width":19.8, "height":19.8 }] }
              ] },
            { "type":"group", "id":"overlay", "x":41.75, "y":-12.22,
              "children":[{"type":"rectangle","id":"cell","x":3.5,"y":-4.5,"width":7.2,"height":8.9}] }
        ]
    })).unwrap();
    let owned = root.clone();
    let mut legacy = NodeTree::new();
    legacy.insert_subtree(owned.clone(), None);
    let flat = layout_only_tree(owned);
    let expected_order = legacy
        .keys_top_down()
        .into_iter()
        .map(|key| legacy.nodes[key].schema.id_str())
        .collect::<Vec<_>>();
    assert_eq!(
        flat.keys_top_down()
            .into_iter()
            .map(|key| flat.nodes[key].schema.id_str())
            .collect::<Vec<_>>(),
        expected_order
    );
    assert!(flat
        .nodes
        .values()
        .all(|node| node.schema.children().is_none_or(Vec::is_empty)));

    let mut expected = BTreeMap::new();
    let mut actual = BTreeMap::new();
    let measure = layout_measure_backend();
    collect_layout_rects(&root, &legacy, &mut expected, measure.clone(), None);
    collect_layout_rects(&root, &flat, &mut actual, measure, None);
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), expected_order.len());
    assert_eq!(actual["vector"][2], 10.99);
}
