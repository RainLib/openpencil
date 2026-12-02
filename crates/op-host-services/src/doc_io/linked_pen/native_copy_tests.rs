use super::*;

#[test]
fn linked_native_save_as_rebases_the_manifest_and_retains_real_ref_and_undo() {
    let fixture = Fixture::new(CONSUMER);
    let project = fixture.0.join("design");
    fs::create_dir(&project).unwrap();
    for entry in ["consumer.pen", "v.lib.pen", "kits"] {
        fs::rename(fixture.0.join(entry), project.join(entry)).unwrap();
    }
    // A same-named but different definition in the destination folder
    // must not be selected simply because the original URI would fit it.
    fs::write(fixture.0.join("v.lib.pen"), ALT).unwrap();
    let original = project.join("consumer.pen");
    let (mut state, session) = LinkedPenSession::open_if_linked(&original, Locale::EnUs)
        .unwrap()
        .unwrap();
    let component = session
        .library_catalogue()
        .into_iter()
        .find(|library| library.alias == "v")
        .unwrap()
        .components
        .remove(0);
    let id = insert_asset(&mut state, &component, 0, (160.0, 240.0));
    let copy = fixture.0.join("design-copy.pen");
    // Save As can recover the draft without replacing externally saved work.
    let later = [CONSUMER, b"\n"].concat();
    fs::write(&original, &later).unwrap();
    let mut copied = session.save_as_native(&state, &copy).unwrap();
    assert_eq!(copied.path(), copy.canonicalize().unwrap());
    assert!(copied.issues().is_empty());
    let bytes = fs::read(&copy).unwrap();
    let raw = LinkedPenDocument::parse(&bytes).unwrap();
    assert_eq!(raw.imports().source("v"), Some("design/v.lib.pen"));
    assert_eq!(raw.imports().source("alt"), Some("design/kits/alt.lib.pen"));
    assert_eq!(
        raw.authored_reference_target(id.as_str()).unwrap(),
        "v:card"
    );
    let candidate: Value = serde_json::from_slice(&bytes).unwrap();
    fn find<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
        if node["id"] == id {
            return Some(node);
        }
        node["children"]
            .as_array()?
            .iter()
            .find_map(|child| find(child, id))
    }
    let instance = find(&candidate, id.as_str())
        .unwrap_or_else(|| panic!("expected one authored instance {id:?} in {candidate}"));
    assert!(instance.get("children").is_none());
    assert!(std::str::from_utf8(&bytes)
        .unwrap()
        .contains(r#""precision": 0.123456789012345678901, "label": "\u00e9""#));
    let (cold, cold_session) = LinkedPenSession::open_if_linked(&copy, Locale::EnUs)
        .unwrap()
        .unwrap();
    assert_eq!(state.doc, cold.doc);
    let (paint, unsupported) = cold_session.canvas_projector()(&cold);
    assert!(!unsupported);
    let paint = paint.unwrap();
    let visible = op_editor_core::walkers::find_node(&paint.paint_document().children, &id)
        .or_else(|| {
            paint
                .paint_document()
                .pages
                .as_deref()?
                .iter()
                .find_map(|page| op_editor_core::walkers::find_node(&page.children, &id))
        });
    assert!(matches!(visible, Some(PenNode::Frame(_))));

    assert!(state.undo());
    let target = copied.path().to_owned();
    copied.save(&state, &target).unwrap();
    let expected = std::str::from_utf8(CONSUMER)
        .unwrap()
        .replace("./v.lib.pen", "design/v.lib.pen")
        .replace("kits/alt.lib.pen", "design/kits/alt.lib.pen");
    assert_eq!(fs::read(&copy).unwrap(), expected.as_bytes());
    assert!(state.redo());
    copied.save(&state, &target).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), bytes);
    assert_eq!(fs::read(&original).unwrap(), later);
    assert_eq!(fs::read(project.join("v.lib.pen")).unwrap(), V);
    assert_eq!(fs::read(project.join("kits/alt.lib.pen")).unwrap(), ALT);
    assert_eq!(fs::read(fixture.0.join("v.lib.pen")).unwrap(), ALT);
}

#[test]
fn native_copy_refuses_retargeted_dependency_and_leaves_existing_destination_unchanged() {
    let fixture = Fixture::new(CONSUMER);
    let (state, session) = fixture.open();
    let unrelated = fixture.0.join("unrelated");
    fs::create_dir(&unrelated).unwrap();
    fs::write(unrelated.join("v.lib.pen"), V).unwrap();
    let copy = unrelated.join("copy.pen");
    fs::write(&copy, b"confirmed prior file").unwrap();
    assert!(matches!(
        session.save_as_native(&state, &copy),
        Err(LinkedPenSessionError::NativeCopyDependency { .. })
    ));
    assert_eq!(fs::read(&copy).unwrap(), b"confirmed prior file");
    assert_eq!(fs::read(fixture.consumer()).unwrap(), CONSUMER);
    let target = fixture.0.join("native-copy.pen");
    fs::write(&target, b"explicit overwrite").unwrap();
    session.save_as_native(&state, &target).unwrap();
    assert_eq!(fs::read(&target).unwrap(), CONSUMER);
    assert!(matches!(
        session.save_as_native(&state, &fixture.0.join("v.lib.pen")),
        Err(LinkedPenSessionError::LibraryTarget(_))
    ));
}

#[test]
fn an_absent_native_copy_target_does_not_overwrite_a_racing_create() {
    let fixture = Fixture::new(CONSUMER);
    let (target, original) = files::prepare_copy_target(&fixture.0.join("not-yet.pen")).unwrap();
    assert!(original.is_none());
    fs::write(&target, b"another writer").unwrap();
    assert!(files::write_native_copy(&target, original.as_deref(), CONSUMER).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"another writer");
}

#[test]
fn native_variant_copy_preserves_defined_relative_images_or_refuses_the_move() {
    const VARIANTS: &str =
        include_str!("../../../../../docs/testing/r273-pen-variant-files/variants.pen");
    let mut json: Value = serde_json::from_str(VARIANTS).unwrap();
    let frame = json["children"][0]["children"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|node| node["id"] == "buttons")
        .unwrap();
    frame["children"][0]["fill"] = json!({"type":"image","url":"art.png","enabled":true});
    let fixture = Fixture::new(&serde_json::to_vec(&json).unwrap());
    fs::write(fixture.0.join("art.png"), b"authored source").unwrap();
    let (state, session) = fixture.open();
    assert!(op_editor_core::project_images::relative_image_sources(&state.doc).contains("art.png"));
    let same = fixture.0.join("same.pen");
    session.save_as_native(&state, &same).unwrap();
    assert_eq!(
        fs::read(&same).unwrap(),
        fs::read(fixture.consumer()).unwrap()
    );
    let other = fixture.0.join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("art.png"), b"different image").unwrap();
    let moved = other.join("moved.pen");
    assert!(matches!(
        session.save_as_native(&state, &moved),
        Err(LinkedPenSessionError::NativeCopyDependency { dependency, .. }) if dependency == "art.png"
    ));
    assert!(!moved.exists());
    fs::write(other.join("art.png"), b"authored source").unwrap();
    session.save_as_native(&state, &moved).unwrap();
    assert_eq!(
        fs::read(&moved).unwrap(),
        fs::read(fixture.consumer()).unwrap()
    );
}
