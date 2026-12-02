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
    assert_eq!(issues.len(), 5);
    assert_eq!(at("chart").issue, ScriptFrame);
    assert_eq!(at("chart").path, "/children/0/children/1");
    assert_eq!(
        at("live").issue,
        BrowserProjection {
            unsupported: vec!["zoom (kept, clamped for preview)"]
        }
    );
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
    assert_eq!(
        at("embedded").issue,
        BrowserProjection {
            unsupported: vec!["url (kept, not loadable)"]
        }
    );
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
    assert_eq!(value("live")["type"], "rectangle");
    let meta: serde_json::Value =
        serde_json::from_str(value("live")["explain"].as_str().unwrap()).unwrap();
    assert_eq!(meta["url"], "https://example.invalid");
    assert_eq!(meta["zoom"].as_f64(), Some(2.0));
    assert_eq!(value("future")["children"][0]["content"], "Keep me");
    assert_eq!(value("buttons")["children"][0]["reusable"], true);
    assert_eq!(value("buttons")["children"][1]["id"], "large");
    assert_eq!(value("wide")["ref"], "large");
    assert_eq!(value("default")["ref"], "small");
    assert_eq!(value("external")["ref"], "ui:master");
    let resolved = op_editor_core::ref_resolve::resolve_refs_for_canvas(&doc);
    let wide = resolved.pages.unwrap()[0]
        .children
        .iter()
        .find(|node| node.id_str() == "wide")
        .unwrap()
        .clone();
    assert!(
        matches!(wide, PenNode::Rectangle(_)),
        "the selected native shape retains its kind"
    );
    assert!(wide.children().is_none_or(Vec::is_empty));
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
    assert_eq!(
        diagnostic.issue,
        PenDevImportIssue::BrowserProjection {
            unsupported: vec![]
        }
    );
    assert_eq!(diagnostic.path, "/children/0".repeat(depth + 2));
    let mut node = &loaded.loaded.value.pages.as_ref().unwrap()[0].children[0];
    for _ in 0..depth {
        node = &node.children().unwrap()[0];
    }
    let PenNode::Rectangle(rect) = node else {
        panic!("authored Browser instead of a static frame")
    };
    assert!(op_editor_core::browser_layer::is_authored(rect));
    assert_eq!(node.id_str(), "live");
}

#[test]
fn native_browser_fields_survive_canonical_reopen_without_loading_the_site() {
    use op_editor_core::browser_layer::{is_authored, properties, source, BrowserField};
    let input = include_str!("../../../../docs/testing/r275-browser-canvas/native-browser.pen");
    let loaded = load_canonical_with_compatibility(input).unwrap();
    let warnings = &loaded.compatibility.pen_dev_diagnostics;
    assert_eq!(warnings.len(), 3);
    assert!(warnings
        .iter()
        .any(|warning| warning.to_string().contains("scrollX (kept, not applied)")));
    assert!(warnings.iter().any(|warning| warning
        .to_string()
        .contains("deviceId (kept, uses Responsive)")));
    assert!(!loaded.compatibility.needs_schema_upgrade());
    let mut state = EditorState::from_document(loaded.loaded.value);
    state.editor_ui.home.hide();
    let observe = |state: &EditorState, id: &str| {
        let PenNode::Rectangle(rect) = state
            .active_children()
            .iter()
            .find(|n| n.id_str() == id)
            .unwrap()
        else {
            panic!("native Browser projected as an authored Browser");
        };
        assert!(is_authored(rect));
        (
            properties(rect).unwrap(),
            source(rect),
            rect.base.x,
            rect.base.y,
        )
    };
    let (phone, address, x, y) = observe(&state, "known-browser");
    assert_eq!((x, y), (Some(20.0), Some(40.0)));
    assert_eq!(address.unwrap().url(), "https://example.invalid/desk");
    assert_eq!(phone.device().unwrap().width, 390);
    assert_eq!(phone.page_zoom(), 1.25);
    assert_eq!((phone.scroll_x, phone.scroll_y), (Some(12.0), Some(118.0)));
    let (relative, address, ..) = observe(&state, "relative-browser");
    assert_eq!(relative.url.as_deref(), Some("./desk.html"));
    assert!(address.is_none());
    assert_eq!(relative.device().unwrap().width, 1180);
    let (unsupported, address, ..) = observe(&state, "unavailable-browser");
    assert!(address.is_none());
    assert_eq!(
        unsupported.url.as_deref(),
        Some("https://example.invalid/desk?mode=test#top")
    );
    assert_eq!(unsupported.device_id.as_deref(), Some("future-device"));
    assert_eq!(
        unsupported.pen_corner_radius.as_deref(),
        Some(r#"[8,"$radius",4,2]"#)
    );

    state.set_single_selection(op_editor_core::NodeId::new("known-browser"));
    assert!(state.begin_browser_edit(BrowserField::Zoom, 0));
    state.browser_draft_mut().unwrap().insert("90", 1);
    assert!(state.commit_browser_draft());
    let canonical = serde_json::to_string(&state.doc).unwrap();
    let reopened = EditorState::from_document(load_canonical(&canonical).unwrap().value);
    let (edited, ..) = observe(&reopened, "known-browser");
    assert_eq!(edited.zoom, Some(0.9));
    assert_eq!(edited.scroll_y, phone.scroll_y);
    assert_eq!(observe(&reopened, "relative-browser").0, relative);
    assert_eq!(observe(&reopened, "unavailable-browser").0, unsupported);
}

#[test]
fn unknown_nodes_are_not_silently_degraded_in_native_op_files() {
    assert!(load_canonical(
        r#"{"version":"2.26","formatVersion":"1.2","children":[{"type":"script","id":"s"}]}"#
    )
    .is_err());
}
