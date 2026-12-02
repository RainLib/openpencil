use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use jian_ops_schema::node::PenNode;
use op_editor_core::render_backend::Point2D;
use op_editor_core::{IdAllocator, Locale, NodeId, PenNodeExt, SequentialIdAllocator};
use serde_json::{json, Value};

use super::*;

#[path = "native_copy_tests.rs"]
mod native_copy;
#[path = "relocation_tests.rs"]
mod relocation;
#[path = "stage_tests.rs"]
mod stage;
#[path = "variant_tests.rs"]
mod variants;

const CONSUMER: &[u8] =
    include_bytes!("../../../../op-pen-loader/fixtures/linked-pen/consumer.pen");
const V: &[u8] = include_bytes!("../../../../op-pen-loader/fixtures/linked-pen/v.lib.pen");
const ALT: &[u8] = include_bytes!("../../../../op-pen-loader/fixtures/linked-pen/kits/alt.lib.pen");

struct Fixture(PathBuf);

impl Fixture {
    fn new(bytes: &[u8]) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = loop {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("op-linked-pen-{}-{id}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => break Self(dir),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create temp dir: {error}"),
            }
        };
        fs::create_dir(dir.0.join("kits")).unwrap();
        fs::write(dir.consumer(), bytes).unwrap();
        fs::write(dir.0.join("v.lib.pen"), V).unwrap();
        fs::write(dir.0.join("kits/alt.lib.pen"), ALT).unwrap();
        dir
    }

    fn consumer(&self) -> PathBuf {
        self.0.join("consumer.pen")
    }

    fn open(&self) -> (EditorState, LinkedPenSession) {
        LinkedPenSession::open_if_linked(&self.consumer(), Locale::EnUs)
            .unwrap()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn plain_ref(id: &str, target: &str, name: &str, x: f64, y: f64) -> PenNode {
    serde_json::from_value(json!({"type":"ref","id":id,"ref":target,"name":name,"x":x,"y":y}))
        .unwrap()
}

fn insert_asset(
    state: &mut EditorState,
    asset: &LinkedPenComponentAsset,
    before: usize,
    center: (f64, f64),
) -> NodeId {
    let mut allocator = SequentialIdAllocator::for_document(&state.doc, 1).unwrap();
    let id = allocator.allocate(&mut state.collect_node_ids()).unwrap();
    let snapshot = state.snapshot_for_history();
    state.active_children_mut().insert(
        before,
        plain_ref(
            id.as_str(),
            &asset.target,
            &asset.name,
            center.0 - asset.width * 0.5,
            center.1 - asset.height * 0.5,
        ),
    );
    state.set_single_selection(id.clone());
    state.history_push_past(snapshot);
    id
}

#[test]
fn insert_save_reopen_undo_and_redo_retains_authored_refs_and_external_sources() {
    let fixture = Fixture::new(CONSUMER);
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    let catalogue = session.library_catalogue();
    let alt = &catalogue[0].components[0];
    let v = &catalogue[1].components[0];
    let v_id = insert_asset(&mut state, v, 0, (116.0, 241.0));
    let alt_id = insert_asset(&mut state, alt, 2, (242.0, 241.0));
    let local_id = {
        state.set_single_selection(NodeId::new("local-note"));
        state
            .insert_component_ref_at(&NodeId::new("card"), Point2D::new(360.0, 241.0))
            .unwrap()
    };
    assert_eq!(
        state
            .active_children()
            .iter()
            .map(PenNodeExt::id_str)
            .collect::<Vec<_>>(),
        [v_id.as_str(), local_id.as_str(), "sheet", alt_id.as_str()]
    );
    let expected_refs = [
        (v_id.as_str(), "v:card", (60.0, 220.0), [0xDD, 0xEE, 0xFF]),
        (
            alt_id.as_str(),
            "alt:card",
            (180.0, 220.0),
            [0xAA, 0x44, 0x00],
        ),
        (
            local_id.as_str(),
            "card",
            (315.0, 221.0),
            [0xFD, 0xF1, 0xCA],
        ),
    ];
    let render = session.canvas_projector();
    let check_scene = |projection: &LinkedPenProjection, updated: bool| {
        let scene = op_pen_loader::pen_document_to_layout_scene(
            projection.paint_document(),
            &BTreeMap::new(),
            0,
        );
        let page = scene.active_page().unwrap();
        for (id, target, position, color) in expected_refs {
            let node = page.find(id).expect(id);
            assert_eq!((node.bounds.origin.x, node.bounds.origin.y), position);
            let fill = node.fill.unwrap();
            let expected = if updated && target == "v:card" {
                [0x29, 0x4A, 0x6B]
            } else {
                color
            };
            assert_eq!(
                [fill.r, fill.g, fill.b].map(|value| (value * 255.0).round() as u8),
                expected
            );
        }
        let caption = page.find(&format!("{v_id}__v:caption")).unwrap();
        assert_eq!(caption.font_size, if updated { 19.0 } else { 14.0 });
        let original_override = page.find("v-night__v:caption").unwrap();
        assert_eq!(original_override.text.as_deref(), Some("Keep my note"));
    };
    let (projection, staged) = render(&state);
    assert!(!staged);
    let projection = projection.unwrap();
    assert!(
        projection.diagnostics.is_empty(),
        "{:?}",
        projection.diagnostics
    );
    check_scene(&projection, false);
    // All three preview nodes are genuine references in the editor shadow.
    let drafted_shadow = state.doc.clone();
    for (id, target, _, _) in expected_refs {
        assert!(matches!(
            op_editor_core::walkers::find_node(state.active_children(), &NodeId::new(id)),
            Some(PenNode::Ref(reference)) if reference.target == target && reference.children.is_none()
        ));
    }

    session.save(&state, &path).unwrap();
    state.mark_saved_revision();
    let bytes = fs::read(&path).unwrap();
    let consumer: Value = serde_json::from_slice(&bytes).unwrap();
    let rows = consumer["children"][0]["children"].as_array().unwrap();
    for (index, instance) in [
        (0, alt_id.as_str()),
        (2, local_id.as_str()),
        (3, v_id.as_str()),
    ] {
        let (_, target, (x, y), _) = expected_refs
            .iter()
            .find(|entry| entry.0 == instance)
            .unwrap();
        assert_eq!(
            rows[index],
            json!({"type":"ref","id":instance,"ref":target,"name":"card","x":x,"y":y})
        );
    }
    let original: Value = serde_json::from_slice(CONSUMER).unwrap();
    assert_eq!(rows[1], original["children"][0]["children"][0]);
    assert_eq!(consumer["imports"], original["imports"]);
    assert_eq!(fs::read(fixture.0.join("v.lib.pen")).unwrap(), V);
    assert_eq!(fs::read(fixture.0.join("kits/alt.lib.pen")).unwrap(), ALT);
    let (reopened, reopened_session) = fixture.open();
    assert_eq!(reopened.doc, drafted_shadow);
    let (projection, staged) = reopened_session.canvas_projector()(&reopened);
    assert!(!staged);
    check_scene(&projection.unwrap(), false);

    // Save updates the compare-bytes receipt, not the open-time baseline.
    // Undo and Save can remove session-minted rows without removing originals.
    assert!(state.undo());
    session.save(&state, &path).unwrap();
    assert!(state.undo());
    session.save(&state, &path).unwrap();
    assert!(state.undo());
    session.save(&state, &path).unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        CONSUMER,
        "byte-exact undo to open"
    );
    assert!(state.redo());
    session.save(&state, &path).unwrap();
    assert!(state.redo());
    assert!(state.redo());
    session.save(&state, &path).unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        bytes,
        "redo restores identical native ref tokens"
    );

    let mut updated: Value = serde_json::from_slice(V).unwrap();
    updated["variables"]["surface"]["value"][0]["value"] = json!("#294A6B");
    updated["variables"]["label-size"]["value"] = json!(19);
    updated["children"][0]["children"][0]["width"] = json!(114);
    fs::write(
        fixture.0.join("v.lib.pen"),
        serde_json::to_vec(&updated).unwrap(),
    )
    .unwrap();
    assert_eq!(
        session.library_catalogue(),
        catalogue,
        "tab retains its opening bindings"
    );
    let (projection, staged) = render(&state);
    assert!(!staged);
    check_scene(&projection.unwrap(), false);
    let (reopened, latest) = fixture.open();
    assert_eq!(latest.library_catalogue()[1].components[0].width, 114.0);
    let (projection, staged) = latest.canvas_projector()(&reopened);
    assert!(!staged);
    check_scene(&projection.unwrap(), true);
}

#[test]
fn linked_session_reports_unavailable_libraries_from_the_bound_directory_only() {
    let fixture = Fixture::new(CONSUMER);
    fs::remove_file(fixture.0.join("v.lib.pen")).unwrap();
    fs::write(fixture.0.join("kits/alt.lib.pen"), b"not native Pen").unwrap();
    fs::write(fixture.0.join("kit.lib.pen"), V).unwrap();
    let (_, session) = fixture.open();
    let assets = session.library_catalogue();
    assert_eq!(
        assets
            .iter()
            .map(|asset| (asset.alias.as_str(), asset.relative_uri.as_str()))
            .collect::<Vec<_>>(),
        [("alt", "kits/alt.lib.pen"), ("v", "./v.lib.pen")]
    );
    assert!(assets
        .iter()
        .all(|asset| !asset.available && asset.components.is_empty()));
    assert!(session
        .issues()
        .iter()
        .any(|issue| matches!(issue, LinkedPenIssue::MissingSource { alias, .. } if alias == "v")));
    assert!(session.issues().iter().any(
        |issue| matches!(issue, LinkedPenIssue::InvalidSource { alias, .. } if alias == "alt")
    ));
}

#[test]
fn unsupported_structural_drafts_cannot_change_the_saved_consumer() {
    let fixture = Fixture::new(
        br#"{
      "version":"2.26","imports":{"v":"./v.lib.pen"},"pages":[
        {"id":"p1","name":"One","children":[
          {"type":"frame","id":"frame","width":32,"height":32,"children":[]},
          {"type":"rectangle","id":"other","width":4,"height":4}]},
        {"id":"p2","name":"Two","children":[]}
      ]
    }"#,
    );
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    let library = session.library_catalogue();
    let asset = &library[0].components[0];
    let before = fs::read(&path).unwrap();
    let baseline = state.doc.clone();
    let render = session.canvas_projector();
    let assert_staged = |state: &EditorState, session: &mut LinkedPenSession, expected: &[u8]| {
        let (projection, staged) = render(state);
        assert!(staged);
        assert!(
            projection.is_some(),
            "renders the last saved revision instead"
        );
        assert!(session.save(state, &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), expected);
    };

    for target in ["v:nope", "fake:card", "frame", "other"] {
        state.doc = baseline.clone();
        state
            .active_children_mut()
            .push(plain_ref("n1", target, "card", 30.0, 50.0));
        assert_staged(&state, &mut session, &before);
    }

    state.doc = baseline.clone();
    let custom = serde_json::from_value(json!({
        "type":"ref","id":"n1","ref":"v:card","name":"card","x":30.0,"y":50.0,"opacity":0.5
    }))
    .unwrap();
    state.active_children_mut().push(custom);
    assert_staged(&state, &mut session, &before);

    state.doc = baseline.clone();
    state.active_children_mut()[1]
        .children_mut()
        .unwrap()
        .push(plain_ref("n1", "v:card", "card", 30.0, 50.0));
    assert_staged(&state, &mut session, &before);
    state.doc = baseline.clone();
    state.active_children_mut().remove(0);
    assert_staged(&state, &mut session, &before);
    state.doc = baseline.clone();
    state.active_children_mut().swap(0, 1);
    assert_staged(&state, &mut session, &before);
    state.doc = baseline;
    insert_asset(&mut state, asset, 1, (30.0, 50.0));
    insert_asset(&mut state, asset, 1, (60.0, 50.0));
    assert!(!render(&state).1);
    let accepted = state.doc.clone();
    state.active_children_mut().swap(1, 2);
    assert_staged(&state, &mut session, &before);
    state.doc = accepted.clone();
    session.save(&state, &path).unwrap();
    let supported = fs::read(&path).unwrap();

    // A formerly valid ref may be removed by undo, but a retained reference
    // that changes its root list is an unsupported reparent operation.
    let moved = state.active_children_mut().remove(1);
    state.doc.pages.as_mut().unwrap()[1].children.push(moved);
    assert_staged(&state, &mut session, &supported);
    state.doc = accepted;
    state.active_children_mut().swap(2, 3);
    assert_staged(&state, &mut session, &supported);
    assert_eq!(fs::read(fixture.0.join("v.lib.pen")).unwrap(), V);
}

#[test]
fn inserting_never_bypasses_the_exact_compare_before_save() {
    let fixture = Fixture::new(CONSUMER);
    let (mut state, mut session) = fixture.open();
    let path = session.path().to_owned();
    let asset = session.library_catalogue().remove(0).components.remove(0);
    insert_asset(&mut state, &asset, 0, (25.0, 30.0));
    let mut external = CONSUMER.to_vec();
    external.push(b' ');
    fs::write(&path, &external).unwrap();
    assert!(matches!(
        session.save(&state, &path),
        Err(LinkedPenSessionError::ExternalChange(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), external);
    assert_eq!(fs::read(fixture.0.join("kits/alt.lib.pen")).unwrap(), ALT);
}
