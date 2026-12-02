use super::*;
use op_pen_loader::payload::linked_pen::{
    LinkedPenComponentAsset, LinkedPenEdit, LinkedPenEditError, LinkedPenReferenceInsertion,
    LinkedPenRootList,
};

#[test]
fn relocated_insertion_history_is_not_a_catalogue_or_a_new_insert_permit() {
    let original = LinkedPenDocument::parse(CONSUMER).unwrap();
    let old = original.library_catalogue(&both(V)).unwrap();
    let bytes = original
        .relocate_library_import("v", "kits/recovered.lib.pen")
        .unwrap();
    let moved = LinkedPenDocument::parse(&bytes).unwrap();
    let different_library = br#"{"version":"2.26","children":[]}"#;
    let sources = both(different_library);
    let mut new = moved.library_catalogue(&sources).unwrap();
    let remembered = insertion(LinkedPenRootList::Page(0), 0, "n31");
    new.retain_insertion_history(&old, Some("v"), [remembered.identity()]);
    assert!(new.libraries()[1].available && new.libraries()[1].components.is_empty());
    for novel in [
        LinkedPenReferenceInsertion {
            instance_id: "n32",
            ..remembered
        },
        LinkedPenReferenceInsertion {
            name: "Fabricated name",
            ..remembered
        },
        LinkedPenReferenceInsertion {
            target: "v:other",
            ..remembered
        },
    ] {
        assert!(matches!(
            moved.apply_authored_changes(&[], &[novel], &new),
            Err(LinkedPenEditError::UnknownInsertTarget { .. })
        ));
    }
    let bytes = moved
        .apply_authored_changes(&[], &[remembered], &new)
        .unwrap();
    let doc = LinkedPenDocument::parse(&bytes).unwrap();
    assert_eq!(doc.authored_reference_target("n31").unwrap(), "v:card");
    let projection = doc.project_for_canvas(&sources, &BTreeMap::new()).unwrap();
    assert!(projection.diagnostics.iter().any(|issue| matches!(issue,
        LinkedPenIssue::UnresolvedReference { instance_id, reason: LinkedReferenceProblem::MissingReusableComponent, .. }
            if instance_id == "n31"
    )));
    assert!(scene(&projection)
        .active_page()
        .unwrap()
        .find("n31")
        .is_none());
}

#[test]
fn catalogue_contains_only_bound_unique_reusable_components_with_exact_aliases() {
    let consumer = LinkedPenDocument::parse(CONSUMER).unwrap();
    let catalogue = consumer.library_catalogue(&both(V)).unwrap();
    let assets = catalogue.libraries();
    assert_eq!(assets.len(), 2);
    for (library, alias, uri, width) in [
        (&assets[0], "alt", "kits/alt.lib.pen", 124.0),
        (&assets[1], "v", "./v.lib.pen", 112.0),
    ] {
        assert_eq!(library.alias, alias);
        assert_eq!(library.relative_uri, uri);
        assert!(library.available);
        assert_eq!(
            library.components,
            [LinkedPenComponentAsset {
                target: format!("{alias}:card"),
                name: "card".into(),
                width,
                height: 42.0,
            }]
        );
    }

    let consumer = LinkedPenDocument::parse(
        br#"{"version":"2.26","imports":{"v":"./v.lib.pen","broken":"broken.lib.pen","lost":"lost.lib.pen","shape":"shape.lib.pen"},"children":[]}"#,
    )
    .unwrap();
    let source = br#"{"version":"2.26","children":[
        {"type":"frame","id":"valid","name":"Named component","reusable":true,"width":13.25,"height":"fit_content(12)"},
        {"type":"frame","id":"twice","reusable":true},
        {"type":"text","id":"twice","content":"not reusable"},
        {"type":"frame","id":"false","reusable":false},
        {"type":"frame","id":"axes","reusable":{"Size":"M"}},
        {"type":"script","id":"script","reusable":true,"scriptUri":"download.js"},
        {"type":"frame","id":"knockoff","reusable":true,"children":[{"type":"ref","id":"nested","ref":"valid"}]},
        {"type":"frame","id":"token","reusable":true,"fill":"$not-defined"},
        {"type":"frame","id":"bad-schema","reusable":true,"rotation":{"not":"numeric"}}
    ]}"#;
    let bindings = BTreeMap::from([
        ("broken", b"not native JSON".as_slice()),
        ("other", V),
        (
            "shape",
            br#"{"version":"2.26","children":"not a layer list"}"#.as_slice(),
        ),
        ("v", source.as_slice()),
    ]);
    let catalogue = consumer.library_catalogue(&bindings).unwrap();
    let assets = catalogue.libraries();
    assert_eq!(
        assets
            .iter()
            .map(|asset| asset.alias.as_str())
            .collect::<Vec<_>>(),
        ["broken", "lost", "shape", "v"]
    );
    for asset in &assets[..3] {
        assert!(!asset.available);
        assert!(asset.components.is_empty());
    }
    assert!(assets[3].available);
    assert_eq!(
        assets[3].components,
        [LinkedPenComponentAsset {
            target: "v:valid".into(),
            name: "Named component".into(),
            width: 13.25,
            height: 0.0,
        }]
    );
}

fn insertion(list: LinkedPenRootList, before: usize, id: &str) -> LinkedPenReferenceInsertion<'_> {
    LinkedPenReferenceInsertion {
        list,
        before,
        instance_id: id,
        target: "v:card",
        name: "card",
        position: (2.25, -1.5),
    }
}

fn token(id: &str, target: &str) -> String {
    format!(r#"{{"type":"ref","id":"{id}","ref":"{target}","name":"card","x":2.25,"y":-1.5}}"#)
}

fn canonical_ids(bytes: &[u8], list: LinkedPenRootList) -> Vec<String> {
    let document = op_pen_loader::load_canonical(std::str::from_utf8(bytes).unwrap())
        .unwrap()
        .value;
    let children = match list {
        LinkedPenRootList::Document => &document.children,
        LinkedPenRootList::Page(index) => &document.pages.as_ref().unwrap()[index].children,
    };
    let children = serde_json::to_value(children).unwrap();
    children
        .as_array()
        .unwrap()
        .iter()
        .map(|child| child["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn first_middle_end_and_same_gap_are_byte_insertions_in_inverse_paint_order() {
    let tail = r#"{"type":"rectangle","id":"tail","width":11,"height":7,"futurePrecision":0.123456789012345678901}"#;
    let head = r#"{"future":"\u00e9","content":"untouched","type":"text","id":"head"}"#;
    let wrap = |rows: &str| {
        format!(
        "{{\n  \"version\":\"2.26\",\"imports\":{{\"v\":\"./v.lib.pen\",\"alt\":\"kits/alt.lib.pen\"}},\n  \"children\": [ {rows}\r\n  ], \"untouched\": true\n}}"
    )
    };
    let input = wrap(&format!("{tail} ,\n  {head}"));
    let authored = LinkedPenDocument::parse(input.as_bytes()).unwrap();
    let assets = authored.library_catalogue(&both(V)).unwrap();
    let list = LinkedPenRootList::Document;
    assert_eq!(canonical_ids(input.as_bytes(), list), ["head", "tail"]);
    let inserts = [
        insertion(list, 0, "n1"),
        LinkedPenReferenceInsertion {
            target: "alt:card",
            ..insertion(list, 1, "n2")
        },
        insertion(list, 1, "n3"),
        insertion(list, 2, "n4"),
    ];
    let saved = authored
        .apply_authored_changes(
            &[LinkedPenEdit::SetLocalText {
                node_id: "head",
                content: "edited",
            }],
            &inserts,
            &assets,
        )
        .unwrap();
    let (first, second, third, last) = (
        token("n1", "v:card"),
        token("n2", "alt:card"),
        token("n3", "v:card"),
        token("n4", "v:card"),
    );
    let expected = wrap(&format!(
        "{last},{tail} ,\n  {third},{second},{},{first}",
        head.replace("untouched", "edited"),
    ));
    assert_eq!(saved.as_ref(), expected.as_bytes());
    assert_eq!(
        canonical_ids(&saved, list),
        ["n1", "head", "n2", "n3", "tail", "n4"]
    );
    let reopened = LinkedPenDocument::parse(&saved).unwrap();
    let projection = reopened
        .project_for_canvas(&both(V), &BTreeMap::new())
        .unwrap();
    assert!(
        projection.diagnostics.is_empty(),
        "{:?}",
        projection.diagnostics
    );
    let painted = scene(&projection);
    rgb(at(&painted, "n1"), [0xDD, 0xEE, 0xFF]);
    rgb(at(&painted, "n2"), [0xAA, 0x44, 0x00]);
    assert_eq!(
        at(&painted, "n2__alt:caption").text.as_deref(),
        Some("Another edition")
    );
    assert_eq!(authored.authored_bytes(), input.as_bytes());
}

#[test]
fn explicit_and_lifted_page_lists_are_addressed_in_canonical_order() {
    let input = br#"{"version":"2.26","imports":{"v":"./v.lib.pen"},"pages":[{"id":"p1","name":"Explicit","children":[  ]}],
        "children":[{"type":"page","id":"p2","children":[{"type":"rectangle","id":"r","width":2,"height":3}]},
        {"type":"rectangle","id":"loose","width":1,"height":1}]}"#;
    let authored = LinkedPenDocument::parse(input).unwrap();
    let assets = authored.library_catalogue(&both(V)).unwrap();
    let explicit = LinkedPenRootList::Page(0);
    let lifted = LinkedPenRootList::Page(1);
    let synthetic = LinkedPenRootList::Page(2);
    let saved = authored
        .apply_authored_changes(
            &[],
            &[
                insertion(explicit, 0, "n1"),
                insertion(explicit, 0, "n2"),
                insertion(lifted, 0, "n3"),
            ],
            &assets,
        )
        .unwrap();
    assert_eq!(canonical_ids(&saved, explicit), ["n1", "n2"]);
    assert_eq!(canonical_ids(&saved, lifted), ["n3", "r"]);
    assert_eq!(canonical_ids(&saved, synthetic), ["loose"]);
    let expected = std::str::from_utf8(input)
        .unwrap()
        .replace(
            "[  ]",
            &format!("[{},{}  ]", token("n2", "v:card"), token("n1", "v:card")),
        )
        .replace(
            r#""height":3}]"#,
            &format!(r#""height":3}},{}]"#, token("n3", "v:card")),
        );
    assert_eq!(saved.as_ref(), expected.as_bytes());
    assert!(matches!(
        authored.apply_authored_changes(&[], &[insertion(synthetic, 1, "n1")], &assets),
        Err(LinkedPenEditError::UnsupportedRootList { list }) if list == synthetic
    ));
    let absent = LinkedPenDocument::parse(
        br#"{"version":"2.26","imports":{"v":"./v.lib.pen"},"children":[{"type":"page","id":"no-array"}]}"#,
    ).unwrap();
    assert!(matches!(
        absent.apply_authored_changes(&[], &[insertion(explicit, 0, "n1")], &assets),
        Err(LinkedPenEditError::UnsupportedRootList { list }) if list == explicit
    ));
}

#[test]
fn insertion_rejects_fake_names_and_targets_invalid_geometry_ids_and_gap() {
    let input = br#"{"version":"2.26","imports":{"v":"./v.lib.pen","missing":"missing.lib.pen"},"children":[
        {"type":"rectangle","id":"n4","width":2,"height":1},
        {"type":"frame","id":"n5__caption"},
        {"type":"ref","id":"n6","ref":"v:card","descendants":{"v:caption":{"type":"text","id":"n7","content":"Existing"}}}
    ]}"#;
    let authored = LinkedPenDocument::parse(input).unwrap();
    let assets = authored.library_catalogue(&both(V)).unwrap();
    let list = LinkedPenRootList::Document;
    let new = insertion(list, 0, "n1");
    let attempt = |edits: &[LinkedPenReferenceInsertion<'_>]| {
        authored.apply_authored_changes(&[], edits, &assets)
    };
    for target in [
        "alt:card",
        "missing:card",
        "v:caption",
        "v:bogus",
        "V:card",
        "n4",
        "v:card__caption",
    ] {
        assert!(matches!(
            attempt(&[LinkedPenReferenceInsertion { target, ..new }]),
            Err(LinkedPenEditError::UnknownInsertTarget { target: rejected }) if rejected == target
        ));
    }
    for id in ["n4", "n5", "n7"] {
        assert!(
            matches!(attempt(&[insertion(list, 0, id)]), Err(LinkedPenEditError::InsertIdInUse { id: rejected }) if rejected == id)
        );
    }
    assert!(matches!(
        attempt(&[new, new]),
        Err(LinkedPenEditError::InsertIdInUse { .. })
    ));
    for id in [
        "n0",
        "n0002",
        "v:n2",
        "n1__v:caption",
        "n18446744073709551615",
    ] {
        assert!(matches!(
            attempt(&[insertion(list, 0, id)]),
            Err(LinkedPenEditError::InvalidLayerId { .. })
        ));
    }
    assert!(matches!(
        attempt(&[LinkedPenReferenceInsertion {
            name: "Custom copy",
            ..new
        }]),
        Err(LinkedPenEditError::InvalidInsertName { .. })
    ));
    assert!(matches!(
        attempt(&[LinkedPenReferenceInsertion {
            position: (f64::INFINITY, 3.0),
            ..new
        }]),
        Err(LinkedPenEditError::InvalidPosition { .. })
    ));
    assert!(matches!(
        attempt(&[insertion(list, 4, "n1")]),
        Err(LinkedPenEditError::InvalidInsertionGap { .. })
    ));
    assert_eq!(authored.authored_bytes(), input);
}
