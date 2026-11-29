use op_pen_loader::payload::linked_pen::{
    LinkedPenDocument, LinkedPenEditError, MAX_DOCUMENT_BYTES,
};
use serde_json::{json, Value};

#[test]
fn adding_the_first_declaration_only_splices_the_root_member_or_empty_object() {
    let absent = br#"
  {"version":"2.26","future":{"imports":{"example":"do not edit"}},
   "note":"keep \"imports\": { } and \u0061", "decimal":0.123456789012345678901,"children":[]} "#;
    let empty =
        br#"{"version":"2.26","impor\u0074s" : {   }, "future":{"imports":{}},"children":[]}"#;
    for (bytes, anchor, replacement) in [
        (
            absent.as_slice(),
            r#"{"version""#,
            r#"{"imports":{"lib":"kits/v.lib.pen"},"version""#,
        ),
        (empty.as_slice(), "{   }", r#"{"lib":"kits/v.lib.pen"   }"#),
    ] {
        let document = LinkedPenDocument::parse(bytes).unwrap();
        let addition = document.add_library_import("kits/v.lib.pen").unwrap();
        assert_eq!(addition.alias, "lib");
        let expected = std::str::from_utf8(bytes)
            .unwrap()
            .replacen(anchor, replacement, 1);
        assert_eq!(addition.bytes, expected.as_bytes());
        assert_eq!(document.authored_bytes(), bytes);
        let loaded = LinkedPenDocument::parse(&addition.bytes).unwrap();
        assert_eq!(
            loaded.imports().declarations().collect::<Vec<_>>(),
            [("lib", "kits/v.lib.pen")]
        );
    }
}

#[test]
fn additional_import_preserves_existing_alias_spelling_and_skips_used_aliases() {
    let bytes = br#"{"version":"2.26",
        "imports" : { "l\u0069b": "./pre\u0076ious.lib.pen", "external-4":"not-bound.lib.pen" },
        "children":[{"type":"ref","id":"orphan","ref":"lib-2:card"}]}"#;
    let doc = LinkedPenDocument::parse(bytes).unwrap();
    let addition = doc.add_library_import("new.lib.pen").unwrap();
    assert_eq!(addition.alias, "lib-3");
    let expected = std::str::from_utf8(bytes).unwrap().replacen(
        r#""imports" : { "#,
        r#""imports" : {"lib-3":"new.lib.pen", "#,
        1,
    );
    assert_eq!(addition.bytes, expected.as_bytes());
    let loaded = LinkedPenDocument::parse(&addition.bytes).unwrap();
    assert_eq!(
        loaded.imports().declarations().collect::<Vec<_>>(),
        [
            ("external-4", "not-bound.lib.pen"),
            ("lib", "./previous.lib.pen"),
            ("lib-3", "new.lib.pen")
        ]
    );
    assert!(matches!(
        doc.add_library_import("previous.lib.pen"),
        Err(LinkedPenEditError::DuplicateImportUri(uri)) if uri == "previous.lib.pen"
    ));
    for invalid in [
        "../library.lib.pen",
        "kits/../library.lib.pen",
        "/library.lib.pen",
        "https://example.test/library.lib.pen",
        r"kits\library.lib.pen",
        "kits/library%20x.lib.pen",
    ] {
        assert!(matches!(
            doc.add_library_import(invalid),
            Err(LinkedPenEditError::InvalidImportUri)
        ));
    }
}

#[test]
fn staging_obeys_existing_manifest_and_document_caps() {
    let imports = (0..32)
        .map(|index| {
            (
                format!("existing-{index}"),
                json!(format!("existing-{index}.lib.pen")),
            )
        })
        .collect::<serde_json::Map<String, Value>>();
    let bytes =
        serde_json::to_vec(&json!({"version":"2.26","imports":imports,"children":[]})).unwrap();
    let doc = LinkedPenDocument::parse(&bytes).unwrap();
    assert!(matches!(
        doc.add_library_import("new.lib.pen"),
        Err(LinkedPenEditError::ImportLimit)
    ));

    let mut full = br#"{"version":"2.26","children":[]}"#.to_vec();
    full.resize(MAX_DOCUMENT_BYTES, b' ');
    let doc = LinkedPenDocument::parse(&full).unwrap();
    assert!(matches!(
        doc.add_library_import("new.lib.pen"),
        Err(LinkedPenEditError::SizeLimit)
    ));
}
