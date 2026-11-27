use crate::{
    editor_state_to_active_page_layout_scene, load_canonical, load_canonical_with_compatibility,
    write_normalized_source_with_current_schema, EditorMeta, PenDevImportIssue,
};
use jian_ops_schema::node::PenNode;
use op_editor_core::render_backend::Point2D;
use op_editor_core::{EditorState, PenNodeExt};

const PAGES: &str = include_str!("../../fixtures/pen-dev-2.26-pages.pen");
const UNSUPPORTED: &str = include_str!("../../fixtures/pen-dev-2.26-unsupported.pen");
const SCRIPT_CHART: &str = include_str!("../../fixtures/pen-dev-2.26-script-chart.pen");

fn ids(nodes: &[PenNode]) -> Vec<&str> {
    nodes.iter().map(PenNodeExt::id_str).collect()
}

#[test]
fn linked_pen_script_stays_inert_and_keeps_neighbor_layers_on_reopen() {
    use op_editor_core::generator::{is_generator, PenScriptFallback};

    let loaded = load_canonical_with_compatibility(SCRIPT_CHART).expect("Pen Script fixture loads");
    let [diagnostic] = loaded.compatibility.pen_dev_diagnostics.as_slice() else {
        panic!("one compatibility issue for the Script");
    };
    assert_eq!(diagnostic.issue, PenDevImportIssue::ScriptFrame);
    assert_eq!(diagnostic.path, "/children/0/children/1");
    assert!(diagnostic.to_string().contains("pencil.input"));
    assert!(!loaded.compatibility.needs_schema_upgrade());

    let doc = loaded.loaded.value;
    let saved = serde_json::to_string(&doc).unwrap();
    assert_eq!(load_canonical(&saved).unwrap().value, doc);
    let layers = &doc.pages.as_ref().unwrap()[0].children;
    assert_eq!(
        ids(layers),
        ["report-label", "monthly-script", "report-board"]
    );
    assert!(matches!(layers[0], PenNode::Text(_)));
    assert!(matches!(layers[1], PenNode::Frame(_)));
    assert!(matches!(layers[2], PenNode::Rectangle(_)));
    let script = &layers[1];
    assert!(
        !is_generator(script),
        "a fallback must never reach a runner"
    );
    assert!(script.children().is_none_or(Vec::is_empty));
    let fallback = PenScriptFallback::from_explain(script.base().explain.as_deref().unwrap());
    assert_eq!(
        fallback.unwrap().script_uri.as_deref(),
        Some("./gen01-metrics.js")
    );
}

#[test]
fn lifts_page_nodes_without_reversing_page_order() {
    let loaded = load_canonical_with_compatibility(PAGES).expect("pen.dev 2.26 loads");
    assert!(loaded.compatibility.normalized_legacy);
    assert!(loaded.compatibility.pen_dev_diagnostics.is_empty());
    let doc = loaded.loaded.value;
    assert!(doc.children.is_empty());
    let pages = doc.pages.as_ref().unwrap();
    assert_eq!(
        pages
            .iter()
            .map(|page| (page.id.as_str(), page.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("PageOne", "Artwork"),
            ("PageTwo", "组件"),
            ("Empty", "Page 3")
        ]
    );
    assert_eq!(
        ids(&pages[0].children),
        ["card-instance", "layers", "flow", "blue", "red"]
    );
    assert_eq!(
        ids(&pages[1].children),
        ["image-node", "card-master", "green"]
    );
    assert!(pages[2].children.is_empty());

    // Both the normal save and the raw-preserving migration writer produce
    // canonical pages. Reopening must not apply the layer reversal twice.
    let saved = serde_json::to_string(&doc).unwrap();
    assert_eq!(load_canonical(&saved).unwrap().value, doc);
    let mut migrated = Vec::new();
    write_normalized_source_with_current_schema(&mut migrated, PAGES, EditorMeta::default())
        .expect("write current schema");
    let migrated =
        load_canonical_with_compatibility(std::str::from_utf8(&migrated).unwrap()).unwrap();
    assert_eq!(migrated.loaded.value.pages, doc.pages);
    assert!(!migrated.compatibility.needs_schema_upgrade());
}

#[test]
fn preserves_layer_overlap_and_flow_positions_on_the_migrated_canvas() {
    let mut state = EditorState::from_document(load_canonical(PAGES).unwrap().value);
    let page = state.active_children();
    assert_eq!(ids(page[1].children().unwrap()), ["over", "under"]);
    assert_eq!(
        ids(page[2].children().unwrap()),
        ["flow-a", "overlay-b", "flow-b", "overlay-a", "flow-c"]
    );
    let scene = editor_state_to_active_page_layout_scene(&state);
    let hit = |x, y| scene.node_at_doc_point(Point2D::new(x, y), 1.0);
    assert_eq!(hit(4.0, 4.0).as_deref(), Some("blue"));
    assert_eq!(hit(109.0, 25.0).as_deref(), Some("overlay-b"));
    assert_eq!(hit(264.0, 22.0).as_deref(), Some("over"));
    let page = &scene.pages[0];
    let y = |id| page.find(id).unwrap().bounds.origin.y;
    assert!(y("flow-a") < y("flow-b") && y("flow-b") < y("flow-c"));

    assert!(state.set_active_page(1));
    let second = editor_state_to_active_page_layout_scene(&state);
    assert_eq!(
        second
            .node_at_doc_point(Point2D::new(4.0, 4.0), 1.0)
            .as_deref(),
        Some("green")
    );
}

#[test]
fn leaves_component_targets_and_relative_assets_resolvable_by_existing_model() {
    let doc = load_canonical(PAGES).unwrap().value;
    let pages = doc.pages.as_ref().unwrap();
    let PenNode::Ref(reference) = &pages[0].children[0] else {
        panic!("instance remains a ref")
    };
    assert_eq!(reference.target, "card-master");
    let PenNode::Image(image) = &pages[1].children[0] else {
        panic!("image node remains an image")
    };
    assert_eq!(image.src.as_ref(), "../shared/café.png");
    let value = serde_json::to_value(&pages[1].children[1]).unwrap();
    let fill = &value["children"][1]["fill"][0];
    assert_eq!(fill["url"], "./assets/card.png");
    assert_eq!(fill["mode"], "fill");

    let resolved = op_editor_core::ref_resolve::resolve_refs_for_canvas(&doc);
    let instance = serde_json::to_value(&resolved.pages.unwrap()[0].children[0]).unwrap();
    assert_eq!(instance["type"], "frame");
    assert_eq!(instance["children"][0]["id"], "card-instance__label");
    assert_eq!(instance["children"][0]["content"], "Instance label");
    let override_fill = &instance["children"][1]["fill"][0];
    assert_eq!(override_fill["url"], "../shared/instance.png");
    assert_eq!(override_fill["mode"], "fit");
}

#[test]
fn existing_pages_keep_their_previous_order_and_semantics() {
    let source = r#"{"version":"2.26","pages":[
      {"id":"b","name":"B","children":[{"type":"rectangle","id":"back"},
        {"type":"rectangle","id":"front"}]}, {"id":"a","name":"A","children":[]}
    ],"children":[]}"#;
    let doc = load_canonical(source).unwrap().value;
    let pages = doc.pages.unwrap();
    assert_eq!((&*pages[0].id, &*pages[1].id), ("b", "a"));
    assert_eq!(ids(&pages[0].children), ["front", "back"]);

    let native = source.replacen(
        r#""version":"2.26""#,
        r#""version":"2.26","formatVersion":"1.2""#,
        1,
    );
    let loaded = load_canonical_with_compatibility(&native).unwrap();
    assert_eq!(loaded.compatibility, Default::default());
    assert_eq!(
        ids(&loaded.loaded.value.pages.unwrap()[0].children),
        ["back", "front"]
    );
}

#[test]
fn hybrid_keeps_existing_pages_and_exposes_loose_layers_without_id_collision() {
    let source = r#"{"version":"2.26","pages":[
      {"id":"pen-import-layers","name":"Existing","children":[{"type":"rectangle","id":"e"}]}
    ],"children":[
      {"type":"rectangle","id":"pen-import-layers-2"},
      {"type":"page","id":"lifted","name":"Lifted","children":[{"type":"rectangle","id":"p"}]},
      {"type":"rectangle","id":"loose-front"}
    ]}"#;
    let mut state = EditorState::from_document(load_canonical(source).unwrap().value);
    assert!(state.doc.children.is_empty());
    let pages = state.doc.pages.as_ref().unwrap();
    assert_eq!(
        pages
            .iter()
            .map(|page| page.id.as_str())
            .collect::<Vec<_>>(),
        ["pen-import-layers", "lifted", "pen-import-layers-3"]
    );
    assert_eq!(ids(&pages[0].children), ["e"]);
    assert_eq!(ids(&pages[1].children), ["p"]);
    assert!(state.set_active_page(2));
    assert_eq!(
        ids(state.active_children()),
        ["loose-front", "pen-import-layers-2"]
    );
}

#[test]
fn unsupported_layers_are_diagnosed_at_source_indices_without_losing_neighbors() {
    use PenDevImportIssue::*;
    let loaded = load_canonical_with_compatibility(UNSUPPORTED).unwrap();
    assert!(
        !loaded.compatibility.needs_schema_upgrade(),
        "a lossy conversion is not an in-place upgrade"
    );
    let issues = &loaded.compatibility.pen_dev_diagnostics;
    let at = |id| {
        issues
            .iter()
            .find(|issue| issue.node_id.as_deref() == Some(id))
            .unwrap()
    };
    assert_eq!(issues.len(), 10);
    assert_eq!(at("chart").issue, ScriptFrame);
    assert_eq!(at("chart").path, "/children/0/children/1");
    assert_eq!(at("live").issue, BrowserFrame);
    assert_eq!(at("buttons").issue, VariantsFrame);
    assert_eq!(at("small").issue, VariantMemberAxesIgnored);
    assert_eq!(at("large").issue, VariantMemberAxesIgnored);
    assert_eq!(
        at("wide").issue,
        VariantSelectionIgnored {
            target: "buttons".into()
        }
    );
    assert_eq!(at("default").issue, at("wide").issue);
    assert_eq!(
        at("external").issue,
        ExternalComponentNotLoaded {
            target: "ui:master".into(),
            library_uri: "./ui.lib.pen".into()
        }
    );
    assert_eq!(
        at("future").issue,
        UnsupportedNodeFrame {
            node_type: "future_widget".into()
        }
    );
    assert_eq!(at("embedded").issue, BrowserFrame);
    assert_eq!(
        at("embedded").path,
        "/children/0/children/9/descendants/slot~1nested~0icon"
    );

    let doc = loaded.loaded.value;
    let layers = &doc.pages.as_ref().unwrap()[0].children;
    assert_eq!(
        ids(layers),
        [
            "modified-chart",
            "front",
            "future",
            "external",
            "default",
            "wide",
            "buttons",
            "live",
            "chart",
            "underlay"
        ]
    );
    let value =
        |id| serde_json::to_value(layers.iter().find(|node| node.id_str() == id).unwrap()).unwrap();
    let chart = value("chart");
    assert_eq!(chart["type"], "frame");
    assert_eq!(chart["name"], "Chart");
    assert_eq!(chart["x"], 15.0);
    assert_eq!(chart["width"], 100.0);
    assert_eq!(chart["children"][0]["id"], "cached-bar");
    assert!(chart.get("scriptUri").is_none() && chart.get("inputs").is_none());
    assert_eq!(value("live")["type"], "frame");
    assert!(value("live").get("url").is_none());
    assert_eq!(value("future")["children"][0]["content"], "Keep me");
    assert_eq!(value("buttons")["children"][0]["reusable"], true);
    assert_eq!(value("buttons")["children"][1]["id"], "large");
    assert_eq!(value("wide")["ref"], "buttons");
    assert_eq!(value("external")["ref"], "ui:master");
    let resolved = op_editor_core::ref_resolve::resolve_refs_for_canvas(&doc);
    let wide = resolved.pages.unwrap()[0]
        .children
        .iter()
        .find(|node| node.id_str() == "wide")
        .unwrap()
        .clone();
    assert_eq!(
        ids(wide.children().unwrap()),
        ["wide__small", "wide__large"],
        "a variant ref shows the static set without claiming selection"
    );
}

#[test]
fn deep_loader_reports_the_same_unsupported_layer_fallback() {
    let depth = 80;
    let mut source =
        String::from(r#"{"version":"2.26","children":[{"type":"page","id":"page","children":["#);
    for i in 0..depth {
        source.push_str(&format!(
            r#"{{"type":"frame","id":"nested-{i}","children":["#
        ));
    }
    source.push_str(r#"{"type":"browser","id":"live"}"#);
    source.push_str(&"]}".repeat(depth));
    source.push_str("]}]}");

    let loaded = load_canonical_with_compatibility(&source).expect("deep pen.dev document loads");
    let diagnostic = &loaded.compatibility.pen_dev_diagnostics[0];
    assert_eq!(diagnostic.issue, PenDevImportIssue::BrowserFrame);
    assert_eq!(diagnostic.path, "/children/0".repeat(depth + 2));
    let mut node = &loaded.loaded.value.pages.as_ref().unwrap()[0].children[0];
    for _ in 0..depth {
        node = &node.children().unwrap()[0];
    }
    assert!(matches!(node, PenNode::Frame(_)));
    assert_eq!(node.id_str(), "live");
}

#[test]
fn unknown_nodes_are_not_silently_degraded_in_native_op_files() {
    assert!(load_canonical(
        r#"{"version":"2.26","formatVersion":"1.2","children":[{"type":"script","id":"s"}]}"#
    )
    .is_err());
}
