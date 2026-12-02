use super::{ScenarioUpdate, WebSyncClient};
use crate::scene_template_catalog::TemplateScene;

const V3: &str = r#"{"document":{"version":"1.0","children":[]},"version":3}"#;

#[test]
fn pull_merges_each_top_level_field_over_nested_metadata() {
    let client = WebSyncClient::new();
    let nested = client
        .next_document_with_metadata(
            r#"{"document":{"version":"1.0","children":[],"editorMeta":{"activePageIndex":4,"preserveAuthoredGeometry":true}},"version":3}"#,
        )
        .expect("valid response")
        .expect("first version");
    assert_eq!(nested.version, 3);
    assert_eq!(nested.active_page_index, 4);
    assert!(nested.preserve_authored_geometry);

    let active_override = client
        .next_document_with_metadata(
            r#"{"document":{"version":"1.0","children":[],"editorMeta":{"activePageIndex":4,"preserveAuthoredGeometry":true}},"version":3,"activePageIndex":2}"#,
        )
        .expect("valid response")
        .expect("first version");
    assert_eq!(active_override.active_page_index, 2);
    assert!(
        active_override.preserve_authored_geometry,
        "an active-page override must not discard nested geometry mode"
    );

    let preserve_override = client
        .next_document_with_metadata(
            r#"{"document":{"version":"1.0","children":[],"editorMeta":{"activePageIndex":4,"preserveAuthoredGeometry":true}},"version":3,"preserveAuthoredGeometry":false}"#,
        )
        .expect("valid response")
        .expect("first version");
    assert_eq!(preserve_override.active_page_index, 4);
    assert!(!preserve_override.preserve_authored_geometry);

    let legacy = client
        .next_document_with_metadata(V3)
        .expect("legacy response stays valid")
        .expect("first version");
    assert_eq!(legacy.active_page_index, 0);
    assert!(!legacy.preserve_authored_geometry);

    let malformed_optional = client
        .next_document_with_metadata(
            r#"{"document":{"version":"1.0","children":[],"editorMeta":{"activePageIndex":5,"preserveAuthoredGeometry":true}},"version":3,"activePageIndex":"bad","preserveAuthoredGeometry":"yes"}"#,
        )
        .expect("invalid optional metadata does not reject the document")
        .expect("first version");
    assert_eq!(malformed_optional.active_page_index, 5);
    assert!(malformed_optional.preserve_authored_geometry);
}

#[test]
fn sync_applies_active_page_and_geometry_as_one_version() {
    let mut client = WebSyncClient::new();
    let body = r#"{"document":{"version":"1.0","children":[],"editorMeta":{"activePageIndex":6,"preserveAuthoredGeometry":true}},"version":8,"activePageIndex":3}"#;
    let mut applied = None;
    assert!(client
        .sync_with_editor_meta(body, |_doc, version, page, preserve, _scenario| {
            applied = Some((version, page, preserve));
            true
        })
        .expect("valid response"));
    assert_eq!(applied, Some((8, 3, true)));
    assert_eq!(client.applied_version(), 8);
}

#[test]
fn baseline_detects_each_editor_meta_change_and_suppresses_own_echo() {
    let mut client = WebSyncClient::new();
    assert!(client.sync(V3, |_d, _v| true).expect("initial sync"));
    let doc = r#"{"version":"1.0","children":[]}"#;
    client.note_applied_snapshot_with_editor_meta(doc, 2, true);
    assert!(!client.editor_meta_needs_push(2, true));
    assert!(client.editor_meta_needs_push(3, true));
    assert!(!client.should_push_with_editor_meta(doc, 2, true));
    assert!(client.should_push_with_editor_meta(doc, 3, true));
    assert!(client.should_push_with_editor_meta(doc, 2, false));

    client.mark_pushed_with_editor_meta(doc, 3, false, 4);
    assert_eq!(client.applied_version(), 4);
    assert!(!client.should_push_with_editor_meta(doc, 3, false));
    let own_echo = r#"{"document":{"version":"1.0","children":[]},"version":4,"activePageIndex":3,"preserveAuthoredGeometry":false}"#;
    assert!(
        client
            .next_document_with_metadata(own_echo)
            .expect("valid echo")
            .is_none(),
        "a metadata-only push acknowledgement must suppress a full-document echo apply"
    );
}

#[test]
fn push_adds_active_page_and_preserve_mode() {
    let doc = r#"{"version":"1.0","children":[]}"#;
    let body = WebSyncClient::wrap_push_body_with_base_and_editor_meta(doc, 7, 3, true);
    let value: serde_json::Value = serde_json::from_str(&body).expect("push json");
    assert_eq!(value["baseVersion"], 7);
    assert_eq!(value["activePageIndex"], 3);
    assert_eq!(value["preserveAuthoredGeometry"], true);

    let metadata_only =
        WebSyncClient::wrap_push_body_with_base_editor_meta_and_mode(doc, 7, 4, false, true);
    let value: serde_json::Value = serde_json::from_str(&metadata_only).expect("push json");
    assert_eq!(value["metadataOnly"], true);
    assert_eq!(value["activePageIndex"], 4);
}

#[test]
fn pull_distinguishes_an_omitted_scene_from_an_explicit_clear() {
    use ScenarioUpdate::{Set, Unspecified};
    let slides = Some(TemplateScene::Slides);
    let doc = r#"{"version":"1.0","children":[]}"#;
    let legacy_deck = r#"{"version":"1.0","children":[],"editorMeta":{"scenario":"slides"}}"#;
    for (document, field, expected) in [
        (doc, "", Unspecified),
        (doc, r#","scenario":42"#, Unspecified),
        (doc, r#","scenario":"slides""#, Set(slides)),
        (legacy_deck, "", Set(slides)),
        (legacy_deck, r#","scenario":null"#, Set(None)),
    ] {
        let response = format!(r#"{{"document":{document},"version":3{field}}}"#);
        let wire = WebSyncClient::new()
            .next_document_with_metadata(&response)
            .expect("valid response")
            .expect("first version");
        assert_eq!(wire.scenario, expected, "{response}");
        assert_eq!(wire.scenario.resolve(slides), expected.resolve(slides));
    }
    assert_eq!(Unspecified.resolve(slides), slides);
    assert_eq!(Set(None).resolve(slides), None);
}

#[test]
fn full_snapshots_send_the_scene_but_view_patches_omit_it() {
    let doc = r#"{"version":"1.0","children":[]}"#;
    let wire = |metadata_only, scenario| {
        let encoded =
            WebSyncClient::wrap_push_body_with_scenario(doc, 7, 2, true, metadata_only, scenario);
        serde_json::from_str::<serde_json::Value>(&encoded).expect("valid push")
    };
    let slides = ScenarioUpdate::Set(Some(TemplateScene::Slides));
    assert_eq!(wire(false, slides)["scenario"], "slides");
    assert_eq!(
        wire(false, ScenarioUpdate::Set(None)).get("scenario"),
        Some(&serde_json::Value::Null)
    );
    let view = wire(true, slides);
    assert_eq!(view["metadataOnly"], true);
    assert!(!view.as_object().unwrap().contains_key("scenario"));
}

#[test]
fn content_hash_does_not_hide_a_scene_change_on_replacement() {
    let mut client = WebSyncClient::new();
    let doc = r#"{"version":"1.0","children":[]}"#;
    let deck = Some(TemplateScene::Slides);
    assert!(!client.should_push_scene_snapshot(doc, 0, false, deck));
    client.mark_pushed_with_editor_meta(doc, 0, false, 3);
    client.note_synced_scenario(deck);
    assert!(!client.should_push_scene_snapshot(doc, 0, false, deck));
    assert!(client.should_push_scene_snapshot(doc, 0, false, None));
    client.note_synced_scenario(None);
    assert!(!client.should_push_scene_snapshot(doc, 0, false, None));
}
