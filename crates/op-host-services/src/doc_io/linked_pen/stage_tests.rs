use super::*;

const ORDINARY: &[u8] = br#"{
  "version":"2.26",
  "future":{"imports":"leave \"imports\" and \u00e9","precision":0.123456789012345678901},
  "children":[{"type":"rectangle","id":"anchor","width":12,"height":8}]
}
"#;

fn ordinary_state(bytes: &[u8]) -> EditorState {
    crate::doc_io::load_editor_state_from_source(std::str::from_utf8(bytes).unwrap(), Locale::EnUs)
        .unwrap()
}

fn assert_fill(session: &LinkedPenSession, state: &EditorState, id: &str, rgb: [u8; 3]) {
    let (projection, staged) = session.canvas_projector()(state);
    assert!(!staged, "expected a representable canvas draft");
    let projection = projection.unwrap();
    assert!(
        projection.diagnostics.is_empty(),
        "{:?}",
        projection.diagnostics
    );
    let scene = op_pen_loader::pen_document_to_layout_scene(
        projection.paint_document(),
        &BTreeMap::new(),
        state.ui.active_page_index,
    );
    let fill = scene
        .active_page()
        .unwrap()
        .find(id)
        .expect(id)
        .fill
        .unwrap();
    assert_eq!(
        [fill.r, fill.g, fill.b].map(|value| (value * 255.0).round() as u8),
        rgb
    );
}

#[test]
fn first_link_is_memory_only_until_a_native_ref_is_saved_and_reopened() {
    let fixture = Fixture::new(ORDINARY);
    let mut state = ordinary_state(ORDINARY);
    let before = state.doc.clone();
    let path = fixture.consumer();
    let source = fixture.0.join("v.lib.pen");
    let mut session = stage_library_link(&path, &source, &state, None).unwrap();
    let path = session.path().to_owned();
    assert_eq!(state.doc, before);
    assert!(!state.is_dirty(), "the caller owns the dirty marker");
    assert!(session.has_pending_library_links());
    assert!(session.protects_library_target(&source));
    assert_eq!(fs::read(&path).unwrap(), ORDINARY);
    let catalogue = session.library_catalogue();
    assert_eq!(catalogue.len(), 1, "undeclared siblings were not bound");
    assert_eq!(catalogue[0].alias, "lib");
    assert_eq!(catalogue[0].relative_uri, "v.lib.pen");
    assert!(catalogue[0].available);
    let asset = &catalogue[0].components[0];
    assert_eq!(asset.target, "lib:card");

    let id = insert_asset(&mut state, asset, 0, (76.25, 46.25));
    assert_fill(&session, &state, id.as_str(), [0xDD, 0xEE, 0xFF]);
    assert_eq!(fs::read(&path).unwrap(), ORDINARY);
    session.save(&state, &path).unwrap();
    assert!(!session.has_pending_library_links());
    let expected = std::str::from_utf8(ORDINARY).unwrap()
        .replacen('{', r#"{"imports":{"lib":"v.lib.pen"},"#, 1)
        .replacen(r#""height":8}]"#, &format!(
            r#""height":8}},{{"type":"ref","id":"{id}","ref":"lib:card","name":"card","x":20.25,"y":25.25}}]"#
        ), 1);
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    let (reopened, reopened_session) = fixture.open();
    assert_eq!(reopened.doc, state.doc);
    assert!(!reopened_session.has_pending_library_links());
    assert_fill(
        &reopened_session,
        &reopened,
        id.as_str(),
        [0xDD, 0xEE, 0xFF],
    );
    assert_eq!(fs::read(source).unwrap(), V);
    assert_eq!(fs::read(fixture.0.join("kits/alt.lib.pen")).unwrap(), ALT);
}

#[test]
fn adding_a_source_does_not_rebase_saved_insertions_or_unsaved_field_edits() {
    let fixture = Fixture::new(CONSUMER);
    let (mut state, mut current) = fixture.open();
    let path = current.path().to_owned();
    let catalogue = current.library_catalogue();
    let first = insert_asset(&mut state, &catalogue[1].components[0], 0, (80.0, 230.0));
    current.save(&state, &path).unwrap();
    state.mark_saved_revision();
    let saved_before_link = fs::read(&path).unwrap();

    let before_edit = state.snapshot_for_history();
    let node = op_editor_core::walkers::find_node_mut(
        state.active_children_mut(),
        &NodeId::new("v-night"),
    )
    .unwrap();
    let PenNode::Ref(reference) = node else {
        panic!("authored original reference")
    };
    reference.base.name = Some("My original instance".into());
    reference.base.x = Some(26.5);
    reference.base.y = Some(19.25);
    state.history_push_past(before_edit);

    // Changing an existing source on disk does not refresh its opening
    // snapshot just because the user chooses a different file.
    let v_path = fixture.0.join("v.lib.pen");
    let mut updated_v: Value = serde_json::from_slice(V).unwrap();
    updated_v["variables"]["surface"]["value"][0]["value"] = json!("#294A6B");
    let updated_v = serde_json::to_vec(&updated_v).unwrap();
    fs::write(&v_path, &updated_v).unwrap();
    let extra_path = fixture.0.join("kits/extra.lib.pen");
    fs::write(&extra_path, ALT).unwrap();
    let draft = state.doc.clone();
    let mut staged = stage_library_link(&path, &extra_path, &state, Some(&current)).unwrap();
    assert_eq!(state.doc, draft);
    assert_eq!(fs::read(&path).unwrap(), saved_before_link);
    assert!(!current.has_pending_library_links());
    assert!(!current.protects_library_target(&extra_path));
    assert!(staged.has_pending_library_links());
    assert!(staged.protects_library_target(&extra_path));
    let additional = staged.library_catalogue();
    assert_eq!(additional[1].relative_uri, "kits/extra.lib.pen");
    assert_eq!(additional[1].components[0].target, "lib:card");
    assert_fill(&staged, &state, first.as_str(), [0xDD, 0xEE, 0xFF]);
    let second = insert_asset(&mut state, &additional[1].components[0], 1, (250.0, 230.0));
    assert_fill(&staged, &state, second.as_str(), [0xAA, 0x44, 0x00]);
    staged.save(&state, &path).unwrap();
    state.mark_saved_revision();

    let saved = fs::read(&path).unwrap();
    let saved_json: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(
        saved_json["imports"],
        json!({
            "alt":"kits/alt.lib.pen", "lib":"kits/extra.lib.pen", "v":"./v.lib.pen"
        })
    );
    let sheet = saved_json["children"][0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["id"] == "sheet")
        .unwrap();
    let original = &sheet["children"][0];
    assert_eq!(original["name"], "My original instance");
    assert_eq!(original["x"], 26.5);
    assert_eq!(original["ref"], "v:card");
    assert_eq!(
        original["descendants"]["v:caption"]["content"],
        "Keep my note"
    );
    let (reopened, latest) = fixture.open();
    assert_eq!(reopened.doc, state.doc);
    assert_fill(&latest, &reopened, first.as_str(), [0x29, 0x4A, 0x6B]);
    assert_fill(&latest, &reopened, second.as_str(), [0xAA, 0x44, 0x00]);
    assert_eq!(fs::read(&v_path).unwrap(), updated_v);
    assert_eq!(fs::read(&extra_path).unwrap(), ALT);

    // All pre-stage editor snapshots are still representable. The import
    // is outside that history, even when returning to the opening shadow.
    assert!(state.undo()); // second insert
    assert!(state.undo()); // move and rename
    assert!(state.undo()); // first insert, which was saved before staging
    staged.save(&state, &path).unwrap();
    let expected = std::str::from_utf8(CONSUMER).unwrap().replacen(
        r#""imports": {"v""#,
        r#""imports": {"lib":"kits/extra.lib.pen","v""#,
        1,
    );
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    assert!(matches!(
        current.save(&state, &path),
        Err(LinkedPenSessionError::ExternalChange(_))
    ));
    assert!(state.redo());
    assert!(state.redo());
    assert!(state.redo());
    staged.save(&state, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved);
}

#[test]
fn empty_manifest_can_stage_multiple_connections_and_stays_pending_on_conflict() {
    let empty = br#"{"version":"2.26","imports":{   },"children":[]}"#;
    let fixture = Fixture::new(empty);
    let state = ordinary_state(empty);
    let path = fixture.consumer();
    let first = stage_library_link(&path, &fixture.0.join("v.lib.pen"), &state, None).unwrap();
    let mut second = stage_library_link(
        &path,
        &fixture.0.join("kits/alt.lib.pen"),
        &state,
        Some(&first),
    )
    .unwrap();
    let path = second.path().to_owned();
    assert!(first.has_pending_library_links());
    assert!(second.has_pending_library_links());
    assert_eq!(fs::read(&path).unwrap(), empty);
    assert_eq!(
        second.library_catalogue()[1].components[0].target,
        "lib-2:card"
    );
    let externally_changed = [empty.as_slice(), b"\n"].concat();
    fs::write(&path, &externally_changed).unwrap();
    assert!(matches!(
        second.save(&state, &path),
        Err(LinkedPenSessionError::ExternalChange(_))
    ));
    assert!(second.has_pending_library_links());
    assert_eq!(fs::read(&path).unwrap(), externally_changed);

    fs::write(&path, empty).unwrap();
    second.save(&state, &path).unwrap();
    assert!(!second.has_pending_library_links());
    assert_eq!(fs::read(&path).unwrap(), br#"{"version":"2.26","imports":{"lib-2":"kits/alt.lib.pen","lib":"v.lib.pen"   },"children":[]}"#);
}

#[test]
fn staging_rejects_existing_paths_stale_sessions_and_unsupported_consumers() {
    let fixture = Fixture::new(CONSUMER);
    let (state, session) = fixture.open();
    let path = session.path();
    let source = fixture.0.join("v.lib.pen");
    assert!(matches!(
        stage_library_link(path, &source, &state, Some(&session)),
        Err(LinkedPenSessionError::LibraryAlreadyLinked(_))
    ));
    let elsewhere = Fixture::new(ORDINARY);
    let elsewhere_path = elsewhere.consumer();
    assert!(matches!(
        stage_library_link(
            &elsewhere_path,
            &elsewhere.0.join("v.lib.pen"),
            &state,
            Some(&session)
        ),
        Err(LinkedPenSessionError::LibrarySessionPathMismatch { .. })
    ));
    assert!(matches!(
        stage_library_link(path, &elsewhere.0.join("v.lib.pen"), &state, Some(&session)),
        Err(LinkedPenSessionError::File { error, .. }) if error.kind() == io::ErrorKind::PermissionDenied
    ));
    let invalid = fixture.0.join("invalid.lib.pen");
    fs::write(&invalid, b"not a Pen source").unwrap();
    assert!(matches!(
        stage_library_link(path, &invalid, &state, Some(&session)),
        Err(LinkedPenSessionError::InvalidLibrarySelection { .. })
    ));
    let folder = fixture.0.join("folder.lib.pen");
    fs::create_dir(&folder).unwrap();
    assert!(matches!(
        stage_library_link(path, &folder, &state, Some(&session)),
        Err(LinkedPenSessionError::File { .. })
    ));
    assert!(stage_library_link(path, Path::new(""), &state, Some(&session)).is_err());
    assert!(matches!(
        stage_library_link(&source, &invalid, &state, None),
        Err(LinkedPenSessionError::UnlinkableConsumer(_))
    ));

    #[cfg(unix)]
    {
        let duplicate = fixture.0.join("same.lib.pen");
        std::os::unix::fs::symlink(&source, &duplicate).unwrap();
        assert!(matches!(
            stage_library_link(path, &duplicate, &state, Some(&session)),
            Err(LinkedPenSessionError::LibraryAlreadyLinked(_))
        ));
        let escape = fixture.0.join("escape.lib.pen");
        std::os::unix::fs::symlink(elsewhere.0.join("v.lib.pen"), &escape).unwrap();
        assert!(matches!(
            stage_library_link(path, &escape, &state, Some(&session)),
            Err(LinkedPenSessionError::File { error, .. }) if error.kind() == io::ErrorKind::PermissionDenied
        ));
    }

    assert_eq!(fs::read(path).unwrap(), CONSUMER);
    let changed = [CONSUMER, b"\n"].concat();
    fs::write(path, &changed).unwrap();
    assert!(matches!(
        stage_library_link(path, &invalid, &state, Some(&session)),
        Err(LinkedPenSessionError::ExternalChange(_))
    ));
    assert_eq!(fs::read(path).unwrap(), changed);
    assert_eq!(fs::read(source).unwrap(), V);
}

#[test]
fn canonical_guard_never_discards_an_ordinary_edit_or_converts_an_op_file() {
    let fixture = Fixture::new(ORDINARY);
    let mut state = ordinary_state(ORDINARY);
    let path = fixture.consumer();
    let source = fixture.0.join("v.lib.pen");
    state.doc.name = Some("Not saved yet".into());
    state.mark_document_changed();
    assert!(matches!(
        stage_library_link(&path, &source, &state, None),
        Err(LinkedPenSessionError::ConsumerEdited(_))
    ));
    assert_eq!(state.doc.name.as_deref(), Some("Not saved yet"));
    assert_eq!(fs::read(&path).unwrap(), ORDINARY);

    let canonical = br#"{"version":"1.0","formatVersion":"1.0","children":[]}"#;
    fs::write(&path, canonical).unwrap();
    assert!(matches!(
        stage_library_link(&path, &source, &state, None),
        Err(LinkedPenSessionError::Parse(LinkedPenError::NotNativePen))
    ));
    assert_eq!(fs::read(&path).unwrap(), canonical);
}
