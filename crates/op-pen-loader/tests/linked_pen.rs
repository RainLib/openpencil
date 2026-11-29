use std::collections::BTreeMap;

use jian_scene::layout_scene::{LayoutScene, SceneNode};
use op_pen_loader::payload::linked_pen::{
    LinkedPenDocument, LinkedPenIssue, LinkedPenProjection, LinkedReferenceProblem,
};
use op_pen_loader::PenDevImportIssue;
use serde_json::{json, Value};

#[path = "linked_pen/authoring.rs"]
mod authoring;
#[path = "linked_pen/box_dash.rs"]
mod box_dash;
#[path = "linked_pen/imports.rs"]
mod imports;
#[path = "linked_pen/insertion.rs"]
mod insertion;

const CONSUMER: &[u8] = include_bytes!("../fixtures/linked-pen/consumer.pen");
const V: &[u8] = include_bytes!("../fixtures/linked-pen/v.lib.pen");
const ALT: &[u8] = include_bytes!("../fixtures/linked-pen/kits/alt.lib.pen");

fn both(v: &[u8]) -> BTreeMap<&'static str, &[u8]> {
    BTreeMap::from([("v", v), ("alt", ALT)])
}

fn updated_v() -> Vec<u8> {
    let mut source: Value = serde_json::from_slice(V).unwrap();
    source["variables"]["surface"]["value"][2]["value"] = json!("#294A6B");
    source["variables"]["label-size"]["value"] = json!(19);
    source["children"][0]["children"][0]["children"][0]["content"] = json!("New source caption");
    serde_json::to_vec(&source).unwrap()
}

fn scene(projection: &LinkedPenProjection) -> LayoutScene {
    op_pen_loader::pen_document_to_layout_scene(projection.paint_document(), &BTreeMap::new(), 0)
}

fn at<'a>(scene: &'a LayoutScene, id: &str) -> &'a SceneNode {
    scene.active_page().expect("page").find(id).expect(id)
}

fn rgb(node: &SceneNode, [red, green, blue]: [u8; 3]) {
    let fill = node.fill.expect("resolved fill");
    for (channel, expected) in [(fill.r, red), (fill.g, green), (fill.b, blue)] {
        assert!(
            (channel - f32::from(expected) / 255.0).abs() < 1e-4,
            "fill for {}: {fill:?}",
            node.id
        );
    }
}

#[test]
fn ordinary_open_still_bypasses_linked_resolution_and_cannot_save_imports_as_typed_data() {
    let canonical =
        op_pen_loader::load_canonical_with_compatibility(std::str::from_utf8(CONSUMER).unwrap())
            .unwrap();
    assert!(canonical
        .compatibility
        .pen_dev_diagnostics
        .iter()
        .any(|diagnostic| {
            diagnostic.issue
                == PenDevImportIssue::ExternalComponentNotLoaded {
                    target: "v:card".into(),
                    library_uri: "./v.lib.pen".into(),
                }
        }));
    let typed = serde_json::to_value(&canonical.loaded.value).unwrap();
    assert!(
        typed.get("imports").is_none(),
        "typed save bypasses the authored manifest"
    );
    let children = typed["pages"][0]["children"][0]["children"]
        .as_array()
        .unwrap();
    let reference = children
        .iter()
        .find(|node| node["id"] == "v-night")
        .unwrap();
    assert_eq!(reference["ref"], "v:card");
    assert!(reference["descendants"].get("v:caption").is_some());
    assert!(
        reference.get("width").is_none(),
        "direct native overrides also need the raw path"
    );

    let ordinary =
        op_pen_loader::pen_document_to_layout_scene(&canonical.loaded.value, &BTreeMap::new(), 0);
    assert!(ordinary.active_page().unwrap().find("v-night").is_none());
    assert!(ordinary.active_page().unwrap().find("local-card").is_some());
}

#[test]
fn reopen_reuses_links_and_updated_source_inheritance_without_moving_overrides() {
    let consumer = LinkedPenDocument::parse(CONSUMER).expect("original Pen");
    assert_eq!(
        consumer.imports().declarations().collect::<Vec<_>>(),
        [("alt", "kits/alt.lib.pen"), ("v", "./v.lib.pen"),]
    );
    let before = consumer
        .project_for_canvas(&both(V), &BTreeMap::new())
        .expect("canvas projection");
    assert!(before.diagnostics.is_empty(), "{:?}", before.diagnostics);
    assert!(before.pen_dev_diagnostics.is_empty());
    assert_eq!(
        before.paint_document().variables.as_ref().unwrap().len(),
        2,
        "sources are not added to the consumer table"
    );
    let before = scene(&before);
    let card = at(&before, "v-night");
    rgb(card, [0x11, 0x22, 0x33]);
    assert!((card.bounds.origin.x - 12.0).abs() < 0.5);
    assert!(
        (card.bounds.size.x - 136.0).abs() < 0.5,
        "native direct width override"
    );
    let caption = at(&before, "v-night__v:caption");
    assert_eq!(caption.text.as_deref(), Some("Keep my note"));
    assert_eq!(caption.font_size, 14.0);
    rgb(caption, [0xAB, 0xCD, 0x01]); // Consumer-authored fill override.
    rgb(at(&before, "v-day"), [0xDD, 0xEE, 0xFF]);
    assert!(
        at(&before, "v-day").bounds.origin.x.abs() < 0.5,
        "master page position must not leak"
    );
    rgb(at(&before, "v-day__v:caption"), [0xEE, 0xBB, 0xAA]);
    rgb(at(&before, "alt-card"), [0xAA, 0x44, 0x00]);
    rgb(at(&before, "alt-card__alt:caption"), [0x22, 0x55, 0x99]);
    rgb(at(&before, "local-card"), [0xFD, 0xF1, 0xCA]);
    assert_eq!(before.pages.len(), 1, "only the consumer page is laid out");
    for id in ["v:card", "alt:card", "caption"] {
        assert!(
            before.active_page().unwrap().find(id).is_none(),
            "source node {id} leaked"
        );
    }

    let saved = consumer.authored_bytes();
    assert_eq!(saved, CONSUMER, "exact no-edit round trip");
    let saved_json: Value = serde_json::from_slice(saved).unwrap();
    let refs = &saved_json["children"][0]["children"][0]["children"];
    assert_eq!(saved_json["imports"]["v"], "./v.lib.pen");
    assert_eq!(refs[0]["type"], "ref");
    assert_eq!(refs[0]["ref"], "v:card");
    assert_eq!(
        refs[0]["descendants"]["v:caption"]["content"],
        "Keep my note"
    );
    assert!(refs[0].get("children").is_none());

    let reopened = LinkedPenDocument::parse(saved).expect("reopen unchanged consumer");
    let after = reopened
        .project_for_canvas(&both(&updated_v()), &BTreeMap::new())
        .expect("updated projection");
    assert!(after.diagnostics.is_empty(), "{:?}", after.diagnostics);
    let after = scene(&after);
    rgb(at(&after, "v-night"), [0x29, 0x4A, 0x6B]);
    let caption = at(&after, "v-night__v:caption");
    assert_eq!(caption.font_size, 19.0);
    assert_eq!(caption.text.as_deref(), Some("Keep my note"));
    rgb(caption, [0xAB, 0xCD, 0x01]);
    assert_eq!(
        at(&after, "v-day__v:caption").text.as_deref(),
        Some("New source caption")
    );
    assert_eq!(at(&before, "alt-card"), at(&after, "alt-card"));
    assert_eq!(reopened.authored_bytes(), CONSUMER);
}

#[test]
fn scoped_theme_and_override_keys_do_not_cross_competing_aliases() {
    let mut consumer: Value = serde_json::from_slice(CONSUMER).unwrap();
    consumer["children"][0]["children"][0]["children"][0]["descendants"]["alt:caption"] =
        json!({"content": "Wrong edition"});
    let bytes = serde_json::to_vec(&consumer).unwrap();
    let consumer = LinkedPenDocument::parse(&bytes).unwrap();
    let active = BTreeMap::from([("alt:Theme".into(), "Night".into())]);
    let projection = consumer.project_for_canvas(&both(V), &active).unwrap();
    assert_eq!(
        projection.diagnostics,
        [LinkedPenIssue::UnmatchedOverride {
            instance_id: "v-night".into(),
            target: "v:card".into(),
            key: "alt:caption".into(),
        }]
    );
    let scene = scene(&projection);
    rgb(at(&scene, "alt-card"), [0x70, 0x33, 0x00]);
    rgb(at(&scene, "v-night"), [0x11, 0x22, 0x33]);
    assert_eq!(
        at(&scene, "v-night__v:caption").text.as_deref(),
        Some("Keep my note")
    );
    assert_eq!(
        at(&scene, "alt-card__alt:caption").text.as_deref(),
        Some("Another edition")
    );
}

#[test]
fn unbound_aliases_stay_explicit_and_never_fall_back_to_a_local_qualified_id() {
    let source = br#"{"version":"2.26","imports":{"missing":"missing.lib.pen","broken":"broken.lib.pen"},"children":[
        {"type":"frame","id":"unknown:card","reusable":true,"width":10,"height":10},
        {"type":"ref","id":"unknown-ref","ref":"unknown:card"},
        {"type":"ref","id":"missing-ref","ref":"missing:card"},
        {"type":"ref","id":"broken-ref","ref":"broken:card"}
    ]}"#;
    let consumer = LinkedPenDocument::parse(source).unwrap();
    let projection = consumer
        .project_for_canvas(
            &BTreeMap::from([
                ("unknown", V),
                ("broken", b"not json".as_slice()),
                ("missing.lib.pen", V), // This interface binds by alias, not by URI.
            ]),
            &BTreeMap::new(),
        )
        .unwrap();
    assert!(projection
        .diagnostics
        .contains(&LinkedPenIssue::MissingSource {
            alias: "missing".into(),
            relative_uri: "missing.lib.pen".into()
        }));
    assert!(projection.diagnostics.iter().any(
        |issue| matches!(issue, LinkedPenIssue::InvalidSource { alias, .. } if alias == "broken")
    ));
    let scene = scene(&projection);
    for (id, target, reason) in [
        (
            "unknown-ref",
            "unknown:card",
            LinkedReferenceProblem::UndeclaredAlias,
        ),
        (
            "missing-ref",
            "missing:card",
            LinkedReferenceProblem::SourceUnavailable,
        ),
        (
            "broken-ref",
            "broken:card",
            LinkedReferenceProblem::SourceUnavailable,
        ),
    ] {
        assert!(projection
            .diagnostics
            .contains(&LinkedPenIssue::UnresolvedReference {
                instance_id: id.into(),
                target: target.into(),
                reason
            }));
        assert!(scene.active_page().unwrap().find(id).is_none());
    }
    assert!(scene.active_page().unwrap().find("unknown:card").is_some());
    assert_eq!(consumer.authored_bytes(), source);
}

#[test]
fn replacement_overrides_report_the_current_projection_boundary() {
    let mut consumer: Value = serde_json::from_slice(CONSUMER).unwrap();
    consumer["children"][0]["children"][0]["children"][0]["descendants"]["v:caption"] = json!({
        "type": "text", "id": "replacement", "content": "Not a property override"
    });
    let bytes = serde_json::to_vec(&consumer).unwrap();
    let consumer = LinkedPenDocument::parse(&bytes).unwrap();
    let projection = consumer
        .project_for_canvas(&both(V), &BTreeMap::new())
        .unwrap();
    assert_eq!(
        projection.diagnostics,
        [LinkedPenIssue::UnresolvedReference {
            instance_id: "v-night".into(),
            target: "v:card".into(),
            reason: LinkedReferenceProblem::UnsupportedOverride("v:caption".into()),
        }]
    );
    let scene = scene(&projection);
    assert!(scene.active_page().unwrap().find("v-night").is_none());
    assert!(scene.active_page().unwrap().find("alt-card").is_some());
    assert_eq!(consumer.authored_bytes(), bytes.as_slice());
}

#[test]
fn manifest_rejects_duplicate_aliases_invalid_types_and_unsupported_uris() {
    for invalid in [
        r#"{"version":"2.26","imports":{"v":"a.lib.pen","v":"b.lib.pen"}}"#,
        r#"{"version":"2.26","imports":{"v":"a.lib.pen"},"imports":{}}"#,
        r#"{"version":"2.26","imports":null}"#,
        r#"{"version":"2.26","imports":{"v":42}}"#,
        r#"{"version":"2.26","imports":{"v:bad":"ok.lib.pen"}}"#,
        r#"{"version":"1.0","imports":{}}"#,
        r#"[]"#,
    ] {
        assert!(
            LinkedPenDocument::parse(invalid.as_bytes()).is_err(),
            "{invalid}"
        );
    }
    for uri in [
        "",
        "/root/a.lib.pen",
        "../a.lib.pen",
        "folder/../a.lib.pen",
        "folder//a.lib.pen",
        "file://a.lib.pen",
        "https://example.test/a.lib.pen",
        "C:\\a.lib.pen",
        "%2e%2e/a.lib.pen",
        "a.lib.pen?file=2",
        "a.lib.pen#sibling",
    ] {
        let doc = json!({"version": "2.26", "imports": {"v": uri}, "children": []});
        assert!(
            LinkedPenDocument::parse(&serde_json::to_vec(&doc).unwrap()).is_err(),
            "{uri}"
        );
    }
    let no_imports = LinkedPenDocument::parse(br#"{"version":"2.26","children":[]}"#).unwrap();
    assert_eq!(no_imports.imports().declarations().count(), 0);
}
