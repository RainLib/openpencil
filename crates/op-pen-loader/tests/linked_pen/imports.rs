use op_pen_loader::payload::linked_pen::{
    LinkedPenDocument, LinkedPenEditError, MAX_DOCUMENT_BYTES,
};
use serde_json::{json, Value};

#[test]
fn relocation_replaces_only_the_decoded_alias_value_span() {
    let bytes = br#"{
      "version":"2.26","impor\u0074s" : { "\u0076": "\u002e/v.lib.pen", "alt":"kits/\u0061lt.lib.pen", "still":"missing.lib.pen" },
      "unknown":{"v":"\u002e/v.lib.pen","ref":"v:card","precision":0.123456789012345678901},
      "children":[{"type":"ref","id":"card","ref":"v:card","x":64.25,"y":83,
       "descendants":{"v:caption":{"content":"My \u0074itle","theme":{"v:Mode":"Night"}}}}]
    }"#;
    let authored = LinkedPenDocument::parse(bytes).unwrap();
    let expected = std::str::from_utf8(bytes).unwrap().replacen(
        r#""\u002e/v.lib.pen""#,
        r#""kits/recovered.lib.pen""#,
        1,
    );
    let replaced = authored
        .relocate_library_import("v", "kits/recovered.lib.pen")
        .unwrap();
    assert_eq!(replaced.as_ref(), expected.as_bytes());
    assert_eq!(authored.authored_bytes(), bytes);
    let reopened = LinkedPenDocument::parse(&replaced).unwrap();
    assert_eq!(
        reopened.authored_reference_target("card").unwrap(),
        "v:card"
    );
    assert_eq!(
        reopened.imports().declarations().collect::<Vec<_>>(),
        [
            ("alt", "kits/alt.lib.pen"),
            ("still", "missing.lib.pen"),
            ("v", "kits/recovered.lib.pen")
        ]
    );
    assert!(matches!(
        authored.relocate_library_import("v", "v.lib.pen").unwrap(),
        std::borrow::Cow::Borrowed(unchanged) if unchanged == bytes
    ));
    assert!(matches!(
        authored.relocate_library_import("V", "new.lib.pen"),
        Err(LinkedPenEditError::UnknownImportAlias(alias)) if alias == "V"
    ));
    assert!(matches!(
        authored.relocate_library_import("v", "./kits/alt.lib.pen"),
        Err(LinkedPenEditError::DuplicateImportUri(_))
    ));
    assert!(matches!(
        authored.relocate_library_import("v", "../new.lib.pen"),
        Err(LinkedPenEditError::InvalidImportUri)
    ));
}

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
