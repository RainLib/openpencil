use super::*;
use crate::test_support::frame;

fn sample_node() -> PenNode {
    // A minimal canonical container node fixture.
    frame("f1", "Frame", 0.0, 0.0, 100.0, 100.0, Vec::new())
}

fn comp(id: &str, name: &str) -> Component {
    Component {
        id: NodeId::new(id),
        name: name.into(),
        root: sample_node(),
    }
}

#[test]
fn find_by_id_returns_match() {
    let mut lib = ComponentLibrary::default();
    lib.insert(comp("n10", "Button"));
    lib.insert(comp("n11", "Card"));
    assert_eq!(lib.find_by_id(&NodeId::new("n10")).unwrap().name, "Button");
    assert!(lib.find_by_id(&NodeId::new("n99")).is_none());
}

#[test]
fn find_by_name_returns_first_match() {
    let mut lib = ComponentLibrary::default();
    lib.insert(comp("n10", "Button"));
    lib.insert(comp("n11", "Card"));
    assert_eq!(lib.find_by_name("Card").unwrap().id, NodeId::new("n11"));
    assert!(lib.find_by_name("Unknown").is_none());
}

#[test]
fn insert_replaces_duplicate_id() {
    let mut lib = ComponentLibrary::default();
    lib.insert(comp("n10", "Button"));
    lib.insert(comp("n10", "ButtonV2"));
    assert_eq!(lib.len(), 1);
    assert_eq!(
        lib.find_by_id(&NodeId::new("n10")).unwrap().name,
        "ButtonV2"
    );
}

#[test]
fn rename_rejects_empty() {
    let mut lib = ComponentLibrary::default();
    lib.insert(comp("n10", "Button"));
    assert!(!lib.rename(&NodeId::new("n10"), "  "));
    assert!(lib.rename(&NodeId::new("n10"), "Renamed"));
    assert_eq!(lib.find_by_id(&NodeId::new("n10")).unwrap().name, "Renamed");
}

#[test]
fn remove_returns_false_for_unknown() {
    let mut lib = ComponentLibrary::default();
    lib.insert(comp("n10", "Button"));
    assert!(!lib.remove(&NodeId::new("n99")));
    assert!(lib.remove(&NodeId::new("n10")));
    assert!(lib.is_empty());
}

#[test]
fn sorted_options_are_shared_and_invalidated_by_metadata_changes() {
    let mut lib = ComponentLibrary::default();
    lib.insert(comp("n10", "Zulu"));
    lib.insert(comp("n11", "Alpha"));

    let first = lib.sorted_options();
    let second = lib.sorted_options();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(first[0].id, "n11");
    assert_eq!(first[1].id, "n10");

    assert!(lib.rename(&NodeId::new("n10"), "Aardvark"));
    let renamed = lib.sorted_options();
    assert!(!Arc::ptr_eq(&first, &renamed));
    assert_eq!(renamed[0].id, "n10");

    lib.insert(comp("n12", "Beta"));
    let inserted = lib.sorted_options();
    assert!(!Arc::ptr_eq(&renamed, &inserted));
    assert_eq!(inserted.len(), 3);
}

#[test]
fn from_document_keeps_only_shallow_metadata_and_resolves_live_root() {
    let mut doc = jian_ops_schema::PenDocument {
        version: "1.0.0".into(),
        name: None,
        themes: None,
        variables: None,
        pages: None,
        children: vec![frame(
            "f1",
            "Frame",
            0.0,
            0.0,
            100.0,
            100.0,
            vec![frame(
                "nested",
                "Nested",
                0.0,
                0.0,
                20.0,
                20.0,
                vec![sample_node()],
            )],
        )],
        format_version: None,
        id: None,
        app: None,
        routes: None,
        state: None,
        lifecycle: None,
        logic_modules: None,
        design_md: None,
        conversion: None,
        motion: None,
        comments: None,
        responsive: None,
    };
    if let PenNode::Frame(f) = &mut doc.children[0] {
        f.reusable = Some(true);
    }
    let lib = ComponentLibrary::from_document(&doc);
    assert_eq!(lib.len(), 1);
    let id = NodeId::new("f1");
    let metadata = lib.find_by_id(&id).unwrap();
    assert_eq!(metadata.name, "Frame");
    assert!(
        metadata.root.children().is_none(),
        "compatibility root must never retain the nested subtree"
    );
    assert!(std::ptr::eq(
        lib.resolved_root(&doc, &id).unwrap(),
        &doc.children[0]
    ));

    // A sibling insert invalidates the compact child-index path. The id
    // verification must reject that path and fall back to the live node.
    doc.children.insert(
        0,
        frame("sibling", "Sibling", 0.0, 0.0, 10.0, 10.0, Vec::new()),
    );
    assert!(std::ptr::eq(
        lib.resolved_root(&doc, &id).unwrap(),
        &doc.children[1]
    ));
    doc.children[1].set_width_px(321.0);
    assert_eq!(
        lib.resolved_root(&doc, &id).unwrap().width_px(),
        Some(321.0)
    );

    doc.children.remove(1);
    assert!(lib.resolved_root(&doc, &id).is_none());
}
