use std::borrow::Cow;
use std::collections::BTreeMap;

use op_pen_loader::payload::linked_pen::{
    LinkedPenDocument, LinkedPenEdit, LinkedPenEditError, LinkedPenError,
};
use serde_json::Value;

use super::{at, both, rgb, scene, updated_v, CONSUMER, V};

#[test]
fn edit_save_and_reopen_the_authored_consumer_with_updated_library_bytes() {
    let consumer = LinkedPenDocument::parse(CONSUMER).unwrap();
    let target = consumer.authored_reference_target("v-night").unwrap();
    assert_eq!(target, "v:card");
    assert_eq!(
        consumer.authored_reference_target("alt-card").unwrap(),
        "alt:card"
    );

    let saved = consumer
        .apply_authored_edits(&[
            LinkedPenEdit::UpdateReference {
                instance_id: "v-night",
                expected_target: &target,
                position: Some((54.5, 18.25)),
                name: Some("Night \"review\""),
            },
            LinkedPenEdit::SetLocalText {
                node_id: "local-note",
                content: "Ready for review",
            },
        ])
        .unwrap();
    assert!(matches!(saved, Cow::Owned(_)));
    let expected = std::str::from_utf8(CONSUMER)
        .unwrap()
        .replace(
            r#""id": "v-night", "ref": "v:card", "x": 12, "y": 10"#,
            r#""id": "v-night","name":"Night \"review\"", "ref": "v:card", "x": 54.5, "y": 18.25"#,
        )
        .replace(
            r#""content": "Draft \u006eote""#,
            r#""content": "Ready for review""#,
        );
    // This also checks the raw future fields, high-precision decimal, key
    // order, escaped labels, relative URI spellings, and all overrides.
    assert_eq!(saved.as_ref(), expected.as_bytes());
    assert_eq!(consumer.authored_bytes(), CONSUMER);

    let reopened = LinkedPenDocument::parse(&saved).unwrap();
    assert_eq!(
        reopened.imports().declarations().collect::<Vec<_>>(),
        [("alt", "kits/alt.lib.pen"), ("v", "./v.lib.pen")]
    );
    assert_eq!(
        reopened.authored_reference_target("v-night").unwrap(),
        "v:card"
    );
    assert_eq!(
        reopened.authored_reference_target("alt-card").unwrap(),
        "alt:card"
    );
    let native: Value = serde_json::from_slice(&saved).unwrap();
    let reference = &native["children"][0]["children"][0]["children"][0];
    assert_eq!(reference["type"], "ref");
    assert_eq!(reference["name"], "Night \"review\"");
    assert_eq!(reference["width"], 136);
    assert_eq!(reference["descendants"]["v:caption"]["fill"], "$ink");
    assert!(
        reference.get("children").is_none(),
        "no copied master content"
    );

    // The edit path takes no library bytes. Reopening can use updated bytes
    // for v while the conflicting alt:card still uses its own unchanged source.
    let before = scene(
        &consumer
            .project_for_canvas(&both(V), &BTreeMap::new())
            .unwrap(),
    );
    let projection = reopened
        .project_for_canvas(&both(&updated_v()), &BTreeMap::new())
        .unwrap();
    assert!(
        projection.diagnostics.is_empty(),
        "{:?}",
        projection.diagnostics
    );
    assert!(projection.pen_dev_diagnostics.is_empty());
    let after = scene(&projection);
    let moved = at(&after, "v-night");
    assert_eq!(
        (moved.bounds.origin.x, moved.bounds.origin.y),
        (55.0, 18.0),
        "the standard adapter uses Taffy's rounded layout"
    );
    assert_eq!(moved.bounds.size.x, 136.0);
    let exact_scene = op_pen_loader::pen_document_to_layout_scene_with_geometry_mode(
        projection.paint_document(),
        &BTreeMap::new(),
        0,
        true,
    );
    let exact = at(&exact_scene, "v-night");
    assert_eq!(
        (
            exact.bounds.origin.x,
            exact.bounds.origin.y,
            exact.bounds.size.x
        ),
        (54.5, 18.25, 136.0),
        "authored geometry mode retains the subpixel position and width override"
    );
    rgb(moved, [0x29, 0x4A, 0x6B]);
    let caption = at(&after, "v-night__v:caption");
    assert_eq!(caption.font_size, 19.0);
    assert_eq!(caption.text.as_deref(), Some("Keep my note"));
    rgb(caption, [0xAB, 0xCD, 0x01]);
    assert_eq!(
        at(&after, "v-day__v:caption").text.as_deref(),
        Some("New source caption")
    );
    assert_eq!(
        at(&after, "local-note").text.as_deref(),
        Some("Ready for review")
    );
    assert_eq!(at(&before, "alt-card"), at(&after, "alt-card"));
    assert_eq!(
        at(&before, "alt-card__alt:caption"),
        at(&after, "alt-card__alt:caption")
    );
    assert_eq!(reopened.authored_bytes(), saved.as_ref());
}

#[test]
fn no_edit_and_equivalent_values_reuse_exact_consumer_bytes() {
    let consumer = LinkedPenDocument::parse(CONSUMER).unwrap();
    let empty = consumer.apply_authored_edits(&[]).unwrap();
    assert!(matches!(empty, Cow::Borrowed(bytes) if bytes == CONSUMER));
    let unchanged = consumer
        .apply_authored_edits(&[
            LinkedPenEdit::UpdateReference {
                instance_id: "v-night",
                expected_target: "v:card",
                position: Some((12.0, 10.0)),
                name: None,
            },
            LinkedPenEdit::SetLocalText {
                node_id: "local-note",
                content: "Draft note",
            },
        ])
        .unwrap();
    assert!(matches!(unchanged, Cow::Borrowed(bytes) if bytes == CONSUMER));
}

#[test]
fn canonical_open_and_paint_projection_are_not_authoring_bases() {
    let consumer = LinkedPenDocument::parse(CONSUMER).unwrap();
    let ordinary =
        op_pen_loader::load_canonical_with_compatibility(std::str::from_utf8(CONSUMER).unwrap())
            .unwrap();
    let paint = consumer
        .project_for_canvas(&both(V), &BTreeMap::new())
        .unwrap();
    let edit = LinkedPenEdit::SetLocalText {
        node_id: "local-note",
        content: "After typing",
    };
    for typed in [&ordinary.loaded.value, paint.paint_document()] {
        let bytes = serde_json::to_vec(typed).unwrap();
        match LinkedPenDocument::parse(&bytes) {
            Err(LinkedPenError::NotNativePen) => {}
            Ok(not_consumer) => assert!(matches!(
                not_consumer.apply_authored_edits(&[edit]),
                Err(LinkedPenEditError::NotLinkedConsumer)
            )),
            Err(error) => panic!("unexpected rejection of canonical output: {error}"),
        }
    }

    // Pasting the manifest back into a render snapshot still does not turn
    // its materialized frame into the authored ref.
    let mut paint = serde_json::to_value(paint.paint_document()).unwrap();
    let native: Value = serde_json::from_slice(CONSUMER).unwrap();
    paint["version"] = native["version"].clone();
    paint["imports"] = native["imports"].clone();
    paint.as_object_mut().unwrap().remove("formatVersion");
    let bytes = serde_json::to_vec(&paint).unwrap();
    let not_authored_ref = LinkedPenDocument::parse(&bytes).unwrap();
    assert!(matches!(
        not_authored_ref.authored_reference_target("v-night"),
        Err(LinkedPenEditError::NotLinkedReference { id }) if id == "v-night"
    ));
}

#[test]
fn edit_validation_is_atomic_for_wrong_target_and_invalid_geometry() {
    let consumer = LinkedPenDocument::parse(CONSUMER).unwrap();
    let local = LinkedPenEdit::SetLocalText {
        node_id: "local-note",
        content: "Not yet saved",
    };
    assert!(matches!(
        consumer.apply_authored_edits(&[
            local,
            LinkedPenEdit::UpdateReference {
                instance_id: "v-night",
                expected_target: "alt:card",
                position: None,
                name: Some("Wrong alias"),
            },
        ]),
        Err(LinkedPenEditError::TargetChanged { id, expected, actual })
            if id == "v-night" && expected == "alt:card" && actual == "v:card"
    ));
    assert!(matches!(
        consumer.apply_authored_edits(&[LinkedPenEdit::UpdateReference {
            instance_id: "v-night",
            expected_target: "v:card",
            position: Some((f64::NAN, 18.25)),
            name: None,
        }]),
        Err(LinkedPenEditError::InvalidPosition { id }) if id == "v-night"
    ));
    assert!(matches!(
        consumer.apply_authored_edits(&[local, local]),
        Err(LinkedPenEditError::DuplicateEdit { id }) if id == "local-note"
    ));
    assert!(matches!(
        consumer.apply_authored_edits(&[LinkedPenEdit::SetLocalText {
            node_id: "v-night__v:caption",
            content: "Virtual paint node",
        }]),
        Err(LinkedPenEditError::InvalidLayerId { id }) if id == "v-night__v:caption"
    ));
    assert!(matches!(
        consumer.authored_reference_target("local-card"),
        Err(LinkedPenEditError::NotLinkedReference { id }) if id == "local-card"
    ));
    assert_eq!(consumer.authored_bytes(), CONSUMER);
}

#[test]
fn edits_only_reach_unique_consumer_layers_and_do_not_replace_rich_values() {
    let input = br#"{"version":"2.26","imports":{"v":"./v.lib.pen"},"children":[
        {"type":"ref","id":"instance","ref":"v:card",
          "children":[{"type":"text","id":"inline","content":"Slot"}],
          "descendants":{"v:caption":{"type":"text","id":"override","content":"Replacement"}}},
        {"type":"ref","id":"unbound","ref":"na:card"},
        {"type":"text","id":"rich","content":[{"content":"Span"}]},
        {"type":"text","id":"repeat","content":"First"},
        {"type":"frame","id":"repeat"}
    ]}"#;
    let consumer = LinkedPenDocument::parse(input).unwrap();
    for missing in ["inline", "override"] {
        assert!(matches!(
            consumer.apply_authored_edits(&[LinkedPenEdit::SetLocalText { node_id: missing, content: "Edit" }]),
            Err(LinkedPenEditError::LayerNotFound { id }) if id == missing
        ));
    }
    assert!(matches!(
        consumer.apply_authored_edits(&[LinkedPenEdit::SetLocalText { node_id: "repeat", content: "Edit" }]),
        Err(LinkedPenEditError::AmbiguousLayer { id }) if id == "repeat"
    ));
    assert!(matches!(
        consumer.apply_authored_edits(&[LinkedPenEdit::SetLocalText { node_id: "rich", content: "Flatten" }]),
        Err(LinkedPenEditError::UnsupportedProperty { id, key: "content" }) if id == "rich"
    ));
    assert!(matches!(
        consumer.authored_reference_target("unbound"),
        Err(LinkedPenEditError::UndeclaredAlias { id, alias }) if id == "unbound" && alias == "na"
    ));
    assert_eq!(consumer.authored_bytes(), input);
}

#[test]
fn absent_fields_are_inserted_but_explicit_null_is_replaced() {
    let raw = br#"{"version":"2.26","imports":{"v":"v.lib.pen"},"pages":[
        {"id":"page","children":[{"type":"ref","ref":"v:card","name":null,"id":"r"}]}
    ]}"#;
    let consumer = LinkedPenDocument::parse(raw).unwrap();
    let bytes = consumer
        .apply_authored_edits(&[LinkedPenEdit::UpdateReference {
            instance_id: "r",
            expected_target: "v:card",
            position: Some((2.5, 3.5)),
            name: Some("Named"),
        }])
        .unwrap();
    let expected = br#"{"version":"2.26","imports":{"v":"v.lib.pen"},"pages":[
        {"id":"page","children":[{"type":"ref","ref":"v:card","name":"Named","id":"r","x":2.5,"y":3.5}]}
    ]}"#;
    assert_eq!(bytes.as_ref(), expected);
    assert_eq!(
        LinkedPenDocument::parse(&bytes)
            .unwrap()
            .authored_reference_target("r")
            .unwrap(),
        "v:card"
    );
}
