use super::*;
use serde_json::json;

const SENSITIVE: &[&str] = &[
    "PAGE_ONLY",
    "SIBLING_ONLY",
    "DOC_ONLY",
    "HIDDEN_ONLY",
    "RUNTIME_ONLY",
    "ENABLED_EXPRESSION_ONLY",
    "OPACITY_EXPRESSION_ONLY",
    "LINK_USER",
    "LINK_PASS",
    "UNEXPORTED_LINK_QUERY",
    "SIGNED_PATH",
    "ASSET_BYTES",
    "STATE_ONLY",
    "HOST_CONFIG_ONLY",
    "PROVIDER_ONLY",
];

fn fixture() -> EditorState {
    let document = r##"{
        "version":"1.1", "name":"DOC_ONLY", "children":[],
        "state":{"local":{"type":"string","default":"HOST_CONFIG_ONLY"}},
        "pages":[
            {"id":"off","name":"Off page","children":[
                {"type":"rectangle","id":"wrong-page","name":"PAGE_ONLY","width":6,"height":8}
            ]},
            {"id":"live","name":"Current","children":[
                {"type":"frame","id":"chosen","name":"Selected frame","x":-165,"y":-321,
                 "width":293,"height":230,"layout":"none","clip":true,
                 "enabled":"'ENABLED_EXPRESSION_ONLY'", "opacity":"'OPACITY_EXPRESSION_ONLY'",
                 "fill":[
                     {"type":"solid","color":"#FFFFFF","explain":"PROVIDER_ONLY"},
                     {"type":"image","url":"https://LINK_USER:LINK_PASS@example.invalid/SIGNED_PATH"}
                 ],
                 "state":{"private":{"type":"string","default":"STATE_ONLY"}},
                 "bindings":{"width":"'RUNTIME_ONLY'"},
                 "children":[
                    {"type":"rectangle","id":"rect","x":38.5,"y":52,"width":180,"height":106,
                     "opacity":0.5,"enabled":true,
                     "fill":[{"type":"solid","color":"#CCCCCC"}]},
                    {"type":"text","id":"caption","x":56,"y":74,
                     "fontFamily":"Inter","fontSize":16,"fontWeight":600,
                     "content":[{"text":"Inspect https://example.invalid/guide?section=typography\nKeep me",
                         "href":"https://LINK_USER:LINK_PASS@example.invalid/SIGNED_PATH?q=UNEXPORTED_LINK_QUERY",
                         "fontWeight":700,"fill":"#111827"}]},
                    {"type":"image","id":"img","width":32,"height":32,
                     "src":"data:image/png;base64,ASSET_BYTES"},
                    {"type":"rectangle","id":"hidden","name":"HIDDEN_ONLY","visible":false,
                     "width":8,"height":8}
                ]},
                {"type":"ellipse","id":"neighbor","name":"SIBLING_ONLY","width":12,"height":12}
            ]}
        ]
    }"##;
    let doc = jian_ops_schema::load_str(document).unwrap().value;
    let mut state = EditorState::from_document(doc);
    assert!(state.set_active_page(1));
    state
}

#[test]
fn selected_layer_json_is_a_static_canonical_projection_not_document_or_app_clipboard() {
    let mut state = fixture();
    state.set_single_selection(NodeId::new("neighbor"));
    assert!(state.copy_selected());
    let clipboard = state.clipboard.clone();
    let id = NodeId::new("chosen");
    state.set_single_selection(id.clone());
    let original = state.doc.clone();
    let canonical = serde_json::to_string(&original).unwrap();
    for sentinel in SENSITIVE {
        assert!(
            canonical.contains(sentinel),
            "test fixture lost {sentinel} before projection"
        );
    }
    let text = state.selected_layer_json(&id).unwrap();
    for sentinel in SENSITIVE {
        assert!(!text.contains(sentinel), "copied unexpected {sentinel}");
    }
    let node: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(node["type"], "frame");
    assert_eq!(node["id"], "chosen");
    assert_eq!(node["x"], -165.0);
    assert_eq!(node["y"], -321.0);
    assert_eq!(node["clipContent"], true);
    assert!(!node.as_object().unwrap().contains_key("clip"));
    assert_eq!(node["fill"], json!([{"type":"solid","color":"#FFFFFF"}]));
    assert_eq!(node["children"].as_array().unwrap().len(), 3);
    let caption = &node["children"][1];
    assert_eq!(
        caption["content"][0]["text"],
        "Inspect https://example.invalid/guide?section=typography\nKeep me"
    );
    assert_eq!(caption["content"][0]["fontWeight"], 700);
    assert!(caption["content"][0].get("href").is_none());
    assert_eq!(node["children"][2]["type"], "image");
    assert!(node["children"][2].get("src").is_none());
    assert!(
        node.get("bindings").is_none()
            && node.get("state").is_none()
            && node.get("version").is_none()
    );
    assert_eq!(state.doc, original);
    assert_eq!(state.clipboard, clipboard);
    assert!(!state.history.can_undo() && !state.is_dirty());
}

#[test]
fn selected_layer_json_keeps_child_coordinates_and_refuses_wrong_targets() {
    let mut state = fixture();
    let rect = NodeId::new("rect");
    assert!(state.selected_layer_json(&rect).is_none());
    state.set_single_selection(rect.clone());
    let node: Value = serde_json::from_str(&state.selected_layer_json(&rect).unwrap()).unwrap();
    assert_eq!(node["x"], 38.5);
    assert_eq!(node["y"], 52.0);
    assert_eq!(node["fill"][0]["type"], "solid");
    assert_eq!(node["opacity"], 0.5);
    assert_eq!(node["enabled"], true);
    assert!(node.get("children").is_none());
    assert!(state.selected_layer_json(&NodeId::new("chosen")).is_none());
    state.toggle_selection(NodeId::new("neighbor"));
    assert!(state.selected_layer_json(&rect).is_none());
    let other = NodeId::new("wrong-page");
    state.set_single_selection(other.clone());
    assert!(state.selected_layer_json(&other).is_none());
}
