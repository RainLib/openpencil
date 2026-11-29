use jian_ops_schema::node::TextContent;
use op_editor_ui::layout_scene::LayoutScene;
use sha2::{Digest, Sha256};

use super::*;

fn scene(session: &LinkedPenSession, editor: &EditorState) -> LayoutScene {
    let (projection, has_unsupported_draft) = session.canvas_projector()(editor);
    assert!(!has_unsupported_draft);
    op_pen_loader::pen_document_to_layout_scene(
        projection.unwrap().paint_document(),
        &BTreeMap::new(),
        editor.ui.active_page_index,
    )
}

fn rgb(scene: &LayoutScene, id: &str) -> [u8; 3] {
    let fill = scene
        .active_page()
        .unwrap()
        .find(id)
        .expect(id)
        .fill
        .unwrap();
    [fill.r, fill.g, fill.b].map(|channel| (channel * 255.0).round() as u8)
}

fn digest(path: &Path) -> Vec<u8> {
    Sha256::digest(fs::read(path).unwrap()).to_vec()
}

#[test]
fn moving_a_used_library_keeps_the_alias_overrides_live_edit_and_undo() {
    let fixture = Fixture::new(CONSUMER);
    let source = fixture.0.join("v.lib.pen");
    let relocated = fixture.0.join("kits/recovered.lib.pen");
    let other = fixture.0.join("kits/alt.lib.pen");
    let selected_digest = digest(&source);
    fs::rename(&source, &relocated).unwrap();
    let (mut editor, mut opening) = fixture.open();
    let path = opening.path().to_owned();
    assert!(opening.issues().iter().any(|issue| matches!(issue,
        LinkedPenIssue::MissingSource { alias, .. } if alias == "v"
    )));
    assert_eq!(
        rgb(&scene(&opening, &editor), "alt-card"),
        [0xAA, 0x44, 0x00]
    );

    // Intentionally change the other source on disk. Relocating v must
    // keep alt's opening bytes, while a later cold reopen sees this change.
    let mut edited_other: Value = serde_json::from_slice(ALT).unwrap();
    edited_other["variables"]["surface"]["value"][0]["value"] = json!("#205B61");
    fs::write(&other, serde_json::to_vec(&edited_other).unwrap()).unwrap();
    let other_digest = digest(&other);

    let snapshot = editor.snapshot_for_history();
    let PenNode::Text(note) = op_editor_core::walkers::find_node_mut(
        editor.active_children_mut(),
        &NodeId::new("local-note"),
    )
    .unwrap() else {
        panic!("fixture local text")
    };
    note.content = TextContent::Plain("Review now".into());
    editor.history_push_past(snapshot);
    let draft = editor.doc.clone();

    let mut staged = stage_library_relocation(&path, "v", &relocated, &editor, &opening).unwrap();
    assert_eq!(editor.doc, draft);
    assert!(staged.has_pending_library_links());
    assert!(!opening.has_pending_library_links());
    assert!(staged.protects_library_target(&relocated));
    assert!(staged.issues().is_empty(), "{:?}", staged.issues());
    let catalogue = staged.library_catalogue();
    assert_eq!(catalogue[1].alias, "v");
    assert_eq!(catalogue[1].relative_uri, "kits/recovered.lib.pen");
    assert_eq!(catalogue[1].components[0].target, "v:card");
    assert!(Rc::ptr_eq(
        &opening.canvas.bindings.sources["alt"],
        &staged.canvas.bindings.sources["alt"]
    ));
    let live = scene(&staged, &editor);
    assert_eq!(rgb(&live, "v-night"), [0x11, 0x22, 0x33]);
    assert_eq!(rgb(&live, "alt-card"), [0xAA, 0x44, 0x00]);
    let page = live.active_page().unwrap();
    let caption = page.find("v-night__v:caption").unwrap();
    assert_eq!(caption.text.as_deref(), Some("Keep my note"));
    assert_eq!(caption.font_size, 14.0);
    assert_eq!(rgb(&live, "v-night__v:caption"), [0xAB, 0xCD, 0x01]);
    assert_eq!(
        page.find("local-note").unwrap().text.as_deref(),
        Some("Review now")
    );
    assert_eq!(fs::read(&path).unwrap(), CONSUMER, "Locate must not write");

    staged.save(&editor, &path).unwrap();
    assert!(!staged.has_pending_library_links());
    let uri_only = std::str::from_utf8(CONSUMER).unwrap().replacen(
        r#""./v.lib.pen""#,
        r#""kits/recovered.lib.pen""#,
        1,
    );
    let expected = uri_only.replacen(r#""Draft \u006eote""#, r#""Review now""#, 1);
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    let (cold_editor, cold) = fixture.open();
    assert_eq!(cold_editor.doc, draft);
    assert!(!cold.has_pending_library_links());
    let cold_scene = scene(&cold, &cold_editor);
    assert_eq!(rgb(&cold_scene, "v-night"), [0x11, 0x22, 0x33]);
    assert_eq!(rgb(&cold_scene, "alt-card"), [0x20, 0x5B, 0x61]);
    assert_eq!(digest(&relocated), selected_digest);
    assert_eq!(digest(&other), other_digest);
    assert!(!source.exists());

    assert!(editor.undo());
    staged.save(&editor, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), uri_only.as_bytes());
    assert!(matches!(
        opening.save(&editor, &path),
        Err(LinkedPenSessionError::ExternalChange(_))
    ));
}

#[test]
fn a_valid_moved_source_without_origins_keeps_authored_and_remembered_refs() {
    let fixture = Fixture::new(CONSUMER);
    let (mut editor, mut opening) = fixture.open();
    let path = opening.path().to_owned();
    let old_asset = opening.library_catalogue()[1].components[0].clone();
    let previous_ref = insert_asset(&mut editor, &old_asset, 0, (140.0, 220.0));
    opening.save(&editor, &path).unwrap();
    let previous_bytes = fs::read(&path).unwrap();

    let prior_source = fixture.0.join("kits/prior.lib.pen");
    fs::rename(fixture.0.join("v.lib.pen"), &prior_source).unwrap();
    let relocated = fixture.0.join("kits/changed.lib.pen");
    let unrelated = br##"{"version":"2.26","children":[
        {"type":"frame","id":"new","name":"New origin","reusable":true,"width":50,"height":10,"fill":"#1DA7A0"}
    ]}"##;
    fs::write(&relocated, unrelated).unwrap();
    let mut stage = stage_library_relocation(&path, "v", &relocated, &editor, &opening).unwrap();
    assert_eq!(fs::read(&path).unwrap(), previous_bytes);
    assert_eq!(stage.library_catalogue()[1].components[0].target, "v:new");
    let unresolved = |issue: &LinkedPenIssue, id: &str| {
        matches!(issue,
            LinkedPenIssue::UnresolvedReference {
                instance_id, target, reason: LinkedReferenceProblem::MissingReusableComponent,
            } if instance_id == id && target == "v:card"
        )
    };
    for id in ["v-night", "v-day", previous_ref.as_str()] {
        assert!(
            stage.issues().iter().any(|issue| unresolved(issue, id)),
            "{id} is absent from diagnostics"
        );
        assert!(scene(&stage, &editor)
            .active_page()
            .unwrap()
            .find(id)
            .is_none());
    }
    assert_eq!(rgb(&scene(&stage, &editor), "alt-card"), [0xAA, 0x44, 0x00]);
    stage.save(&editor, &path).unwrap();
    let bytes = fs::read(&path).unwrap();
    let expected = std::str::from_utf8(&previous_bytes).unwrap().replacen(
        r#""./v.lib.pen""#,
        r#""kits/changed.lib.pen""#,
        1,
    );
    assert_eq!(bytes, expected.as_bytes());
    let document = LinkedPenDocument::parse(&bytes).unwrap();
    assert_eq!(
        document
            .authored_reference_target(previous_ref.as_str())
            .unwrap(),
        "v:card"
    );
    let (reopened, cold) = fixture.open();
    assert_eq!(reopened.doc, editor.doc);
    assert!(cold
        .issues()
        .iter()
        .any(|issue| unresolved(issue, previous_ref.as_str())));

    assert!(editor.undo());
    stage.save(&editor, &path).unwrap();
    assert!(editor.redo());
    stage.save(&editor, &path).unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        bytes,
        "redo keeps the same authored target while unresolved"
    );
    assert_eq!(fs::read(prior_source).unwrap(), V);
    assert_eq!(fs::read(relocated).unwrap(), unrelated);
    assert_eq!(fs::read(fixture.0.join("kits/alt.lib.pen")).unwrap(), ALT);
}

#[test]
fn relocation_rejects_cancelled_invalid_duplicate_and_external_changes() {
    let fixture = Fixture::new(CONSUMER);
    let located = fixture.0.join("kits/located.lib.pen");
    fs::rename(fixture.0.join("v.lib.pen"), &located).unwrap();
    let (editor, opening) = fixture.open();
    let path = opening.path();
    assert!(stage_library_relocation(path, "v", Path::new(""), &editor, &opening).is_err());
    assert!(matches!(
        stage_library_relocation(path, "V", &located, &editor, &opening),
        Err(LinkedPenSessionError::Edit(LinkedPenEditError::UnknownImportAlias(alias))) if alias == "V"
    ));
    let invalid = fixture.0.join("bad.lib.pen");
    fs::write(&invalid, b"not a library").unwrap();
    assert!(matches!(
        stage_library_relocation(path, "v", &invalid, &editor, &opening),
        Err(LinkedPenSessionError::InvalidLibrarySelection { .. })
    ));
    assert!(matches!(
        stage_library_relocation(
            path,
            "v",
            &fixture.0.join("kits/alt.lib.pen"),
            &editor,
            &opening
        ),
        Err(LinkedPenSessionError::LibraryAlreadyLinked(_))
    ));
    let outside = Fixture::new(CONSUMER);
    assert!(matches!(
        stage_library_relocation(path, "v", &outside.0.join("v.lib.pen"), &editor, &opening),
        Err(LinkedPenSessionError::File { error, .. }) if error.kind() == io::ErrorKind::PermissionDenied
    ));
    assert_eq!(fs::read(path).unwrap(), CONSUMER);
    assert!(!opening.has_pending_library_links());

    let external = [CONSUMER, b"\n"].concat();
    fs::write(path, &external).unwrap();
    assert!(matches!(
        stage_library_relocation(path, "v", &located, &editor, &opening),
        Err(LinkedPenSessionError::ExternalChange(_))
    ));
    assert_eq!(fs::read(path).unwrap(), external);
    fs::write(path, CONSUMER).unwrap();

    let mut staged = stage_library_relocation(path, "v", &located, &editor, &opening).unwrap();
    fs::write(path, &external).unwrap();
    assert!(matches!(
        staged.save(&editor, path),
        Err(LinkedPenSessionError::ExternalChange(_))
    ));
    assert!(staged.has_pending_library_links());
    assert_eq!(fs::read(path).unwrap(), external);
    assert_eq!(fs::read(located).unwrap(), V);
}

#[test]
fn locating_a_restored_file_does_not_normalize_its_existing_uri() {
    let fixture = Fixture::new(CONSUMER);
    let source = fixture.0.join("v.lib.pen");
    fs::remove_file(&source).unwrap();
    let (editor, opening) = fixture.open();
    let path = opening.path();
    assert!(!opening.library_catalogue()[1].available);
    fs::write(&source, V).unwrap();
    let mut stage = stage_library_relocation(path, "v", &source, &editor, &opening).unwrap();
    assert!(stage.has_pending_library_links());
    assert_eq!(stage.library_catalogue()[1].relative_uri, "./v.lib.pen");
    assert_eq!(rgb(&scene(&stage, &editor), "v-night"), [0x11, 0x22, 0x33]);
    stage.save(&editor, path).unwrap();
    assert!(!stage.has_pending_library_links());
    assert_eq!(fs::read(path).unwrap(), CONSUMER);
    assert_eq!(fs::read(&source).unwrap(), V);
}
