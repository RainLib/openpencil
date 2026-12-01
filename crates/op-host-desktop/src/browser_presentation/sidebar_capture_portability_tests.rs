//! Real R279 WebKit payload plus the Desktop save worker and a cold editor.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use jian_ops_schema::node::{text::FontWeight, TextContent};
use op_editor_core::{
    browser_fonts::{self, BrowserFonts},
    EditorCommand, Locale,
};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use op_host_services::doc_io::{
    browser_fonts::has_missing_assets, load_desktop_editor_state_with_report,
};
use serde_json::Value;

use super::*;
use crate::save_session::{EnqueueOutcome, SaveSession};

const FAMILY: &str = "OP R279 Fixture";
const PICKED: &str = include_str!("../../../../docs/testing/r279-browser-fonts/picked.wire");
const FULL: &str = include_str!("../../../../docs/testing/r279-browser-fonts/full.wire");
const CHILD_ENV: &str = "OP_R280_PORTABILITY_CHILD";

fn stage(wire: &str, assets: &mut BrowserFonts) -> (PenNode, usize, bool) {
    let (fonts, snapshot) = wire.split_once('\n').unwrap();
    let Converted::Editable {
        mut frame, fonts, ..
    } = convert_capture(CaptureData::Editable {
        snapshot: snapshot.to_owned(),
        fonts: fonts.to_owned(),
    })
    .unwrap()
    else {
        panic!("Browser capture must yield editable layers");
    };
    let outcome = fonts.stage(&mut frame, assets);
    (frame, outcome.staged, outcome.incomplete)
}

/// Optional headless replay of a browser witness supplied by the maintainer.
/// It exercises the same asset staging, insertion and save path after capture.
#[test]
fn replay_live_browser_witness_into_saved_design() {
    let Some(input) = std::env::var_os("OP_BROWSER_CAPTURE_REPLAY_WIRE") else {
        return;
    };
    let output =
        std::env::var_os("OP_BROWSER_CAPTURE_REPLAY_OP").expect("explicit scratch destination");
    let wire = std::fs::read_to_string(input).expect("captured manifest and snapshot");
    let mut state = EditorState::new();
    state.doc.format_version = Some(jian_ops_schema::version::FORMAT_VERSION_CURRENT.to_owned());
    let (frame, fonts, incomplete) = stage(&wire, &mut state.browser_fonts);
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    assert!(insert_editable(&mut state, &scene, frame).is_some());
    op_host_services::doc_io::save_to_path(&state, Path::new(&output)).unwrap();
    eprintln!("Saved Browser witness with {fonts} font assets; fonts incomplete: {incomplete}");
}

#[test]
fn replay_live_browser_witness_cold_font() {
    let (Some(input), Ok(sample)) = (
        std::env::var_os("OP_BROWSER_CAPTURE_REPLAY_OP"),
        std::env::var("OP_BROWSER_CAPTURE_REPLAY_TEXT"),
    ) else {
        return;
    };
    let state = load_desktop_editor_state_with_report(Path::new(&input), Locale::EnUs)
        .unwrap()
        .state;
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    let mut backend = NativeBackend::with_dpi(1.0);
    paint(&mut host, &mut backend);
    let state = host.editor_state();
    let mut pending: Vec<_> = state.active_children().iter().collect();
    while let Some(node) = pending.pop() {
        pending.extend(node.children().into_iter().flatten());
        let PenNode::Text(text) = node else { continue };
        if text.content != TextContent::Plain(sample.clone()) {
            continue;
        }
        let Some(stack) = text.font_family.as_deref() else {
            continue;
        };
        let Some((id, _)) = browser_fonts::reference(stack) else {
            continue;
        };
        let weight = match text.font_weight {
            Some(FontWeight::Number(weight)) => u16::try_from(weight).unwrap(),
            _ => 400,
        };
        let size = text.font_size_px().unwrap() as f32;
        let actual = backend.measure_text_family_styled(&sample, size, stack, weight, false);
        let bytes = state
            .browser_fonts
            .iter()
            .find(|(key, _)| *key == id)
            .unwrap()
            .1;
        let reference = jian_skia::with_font_lock(|| {
            let face = face_at_weight(bytes, weight);
            assert_eq!(*face.font_style().weight(), i32::from(weight));
            skia_safe::Font::new(&face, size)
                .measure_str(&sample, None)
                .0
        });
        assert!((actual - reference).abs() < 0.1);
        eprintln!("Cold native editor resolved a document-owned weight {weight} face");
        return;
    }
    panic!("the witness has no editable text bound to the requested document font");
}

fn face_at_weight(bytes: &[u8], weight: u16) -> skia_safe::Typeface {
    use skia_safe::font_arguments::{variation_position::Coordinate, VariationPosition};
    let face = skia_safe::FontMgr::new()
        .new_from_data(bytes, None)
        .unwrap();
    let tag = skia_safe::FourByteTag::from_chars('w', 'g', 'h', 't');
    let Some(axes) = face.variation_design_parameters() else {
        return face;
    };
    if !axes.iter().any(|axis| axis.tag == tag) {
        return face;
    }
    let coordinates = [Coordinate {
        axis: tag,
        value: weight.into(),
    }];
    let args = skia_safe::FontArguments::new();
    let args = args.set_variation_design_position(VariationPosition {
        coordinates: &coordinates,
    });
    face.clone_with_arguments(&args).unwrap()
}

#[test]
fn browser_font_capture_uses_exact_variable_instances_after_reopening() {
    use base64::Engine as _;
    use serde_json::json;
    let bytes = include_bytes!("../../../../docs/testing/r300-orca-workspaces/variable.woff2");
    let weight_cases = [(400, "AAAA"), (430, "ABAB"), (700, "BBBB")];
    let bindings = weight_cases.iter().map(|(weight, _)| {
        (format!("vf-{weight}"), json!({
            "asset": 0, "stack": "Captured Variable, monospace", "family": "Captured Variable",
            "weight": weight, "italic": false, "variable": true
        }))
    }).collect::<serde_json::Map<String, Value>>();
    let children = weight_cases.iter().enumerate().map(|(index, (weight, text))| json!({
        "kind": "text", "text": text, "rect": {"x":5,"y":index * 40,"w":90,"h":34},
        "styles": { "font-family": format!("vf-{weight}"), "font-size":"32px", "font-weight":weight.to_string() }
    })).collect::<Vec<_>>();
    let manifest = json!({
        "assets": [base64::engine::general_purpose::STANDARD.encode(bytes)], "bindings": bindings
    });
    let snapshot = json!({
        "version": 1, "title": "Variable webfont", "viewport":{"width":200,"height":200},
        "root": { "kind":"element", "tag":"main", "rect":{"x":0,"y":0,"w":200,"h":200}, "children":children },
    });
    let mut state = EditorState::new();
    state.doc.format_version = Some(jian_ops_schema::version::FORMAT_VERSION_CURRENT.to_owned());
    let (frame, staged, incomplete) =
        stage(&format!("{manifest}\n{snapshot}"), &mut state.browser_fonts);
    assert_eq!(staged, 1, "all three weights share the same original WOFF2");
    assert!(!incomplete);
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    assert!(insert_editable(&mut state, &scene, frame).is_some());
    let scratch = Scratch(scratch());
    let file = scratch.0.join("variable.op");
    op_host_services::doc_io::save_to_path(&state, &file).unwrap();
    let state = load_desktop_editor_state_with_report(&file, Locale::EnUs)
        .unwrap()
        .state;
    assert_eq!(state.browser_fonts.len(), 1);
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    let mut backend = NativeBackend::with_dpi(1.0);
    paint(&mut host, &mut backend);
    let mut pending: Vec<_> = host.editor_state().active_children().iter().collect();
    let mut checked = 0;
    while let Some(node) = pending.pop() {
        pending.extend(node.children().into_iter().flatten());
        let PenNode::Text(text) = node else { continue };
        let TextContent::Plain(sample) = &text.content else {
            continue;
        };
        let Some((weight, _)) = weight_cases
            .iter()
            .find(|(_, needle)| *needle == sample.as_str())
        else {
            continue;
        };
        let stack = text.font_family.as_deref().unwrap();
        assert!(browser_fonts::reference(stack).is_some());
        let reference = jian_skia::with_font_lock(|| {
            let instance = face_at_weight(bytes, *weight);
            assert_eq!(*instance.font_style().weight(), i32::from(*weight));
            skia_safe::Font::new(instance, 32.0)
                .measure_str(sample, None)
                .0
        });
        let actual = backend.measure_text_family_styled(sample, 32.0, stack, *weight, false);
        assert!(
            (actual - reference).abs() < 0.1,
            "{weight}: {actual} != {reference}"
        );
        checked += 1;
    }
    assert_eq!(checked, 3);
}

fn staged_state() -> EditorState {
    let mut state = EditorState::new();
    state.doc.format_version = Some(jian_ops_schema::version::FORMAT_VERSION_CURRENT.to_owned());
    let (frame, faces, incomplete) = stage(PICKED, &mut state.browser_fonts);
    assert_eq!(faces, 2, "two aliases reuse one regular file");
    assert!(!incomplete);
    let (_, faces, incomplete) = stage(PICKED, &mut state.browser_fonts);
    assert_eq!(faces, 2);
    assert!(!incomplete);
    assert_eq!(
        state.browser_fonts.len(),
        2,
        "no duplicate copies on recapture"
    );
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    assert!(insert_editable(&mut state, &scene, frame).is_some());
    assert!(state.is_dirty());
    state
}

fn text_samples(state: &EditorState) -> [(NodeId, &str, &str); 2] {
    let mut pending: Vec<_> = state.active_children().iter().collect();
    let (mut regular, mut bold) = (None, None);
    while let Some(node) = pending.pop() {
        if let PenNode::Text(text) = node {
            match &text.content {
                TextContent::Plain(s) if s == "ABBA" => {
                    assert_eq!(text.font_weight, Some(FontWeight::Number(400)));
                    let stack = text.font_family.as_deref().unwrap();
                    let (_, fallback) =
                        browser_fonts::reference(stack).expect("regular asset alias");
                    assert!(fallback.contains(r#""R279 Display Alias", sans-serif"#));
                    regular = Some((NodeId::new(node.id_str()), s.as_str(), stack));
                }
                TextContent::Styled(runs) => {
                    for run in runs.iter().filter(|run| run.font_weight == Some(700)) {
                        let stack = run.font_family.as_deref().unwrap();
                        assert!(
                            browser_fonts::reference(stack).is_some(),
                            "bold asset alias"
                        );
                        bold = Some((NodeId::new(node.id_str()), run.text.as_str(), stack));
                    }
                }
                _ => {}
            }
        }
        pending.extend(node.children().into_iter().flatten());
    }
    [
        regular.expect("editable plain text"),
        bold.expect("editable styled run"),
    ]
}

fn paint(host: &mut WidgetHostNative, backend: &mut NativeBackend) {
    let mut surface = skia_safe::surfaces::raster_n32_premul((900, 700)).unwrap();
    let mut frame = NativeFrameBackend::new(backend, surface.canvas());
    host.paint(&mut frame, 900.0, 700.0);
}

fn check_real_widths(host: &mut WidgetHostNative, backend: &mut NativeBackend, present: [bool; 2]) {
    paint(host, backend);
    for ((_, text, stack), (weight, present)) in text_samples(host.editor_state())
        .into_iter()
        .zip([400, 700].into_iter().zip(present))
    {
        let (id, fallback) = browser_fonts::reference(stack).unwrap();
        let actual = backend.measure_text_family_styled(text, 28.0, stack, weight, false);
        if present {
            let bytes = host
                .editor_state()
                .browser_fonts
                .iter()
                .find(|(key, _)| *key == id)
                .unwrap()
                .1;
            let reference = jian_skia::with_font_lock(|| {
                let face = skia_safe::FontMgr::new()
                    .new_from_data(bytes, None)
                    .unwrap();
                assert_eq!(face.family_name(), FAMILY);
                assert_eq!(*face.font_style().weight(), i32::from(weight));
                skia_safe::Font::new(&face, 28.0).measure_str(text, None).0
            });
            assert!(
                (actual - reference).abs() < 0.1,
                "{weight}: {actual} != real face {reference}"
            );
            let fallback = backend.measure_text_family_styled(text, 28.0, fallback, weight, false);
            assert!(
                (actual - fallback).abs() > 1.0,
                "no synthesized or ambient face for {weight}"
            );
        } else {
            let fallback = backend.measure_text_family_styled(text, 28.0, fallback, weight, false);
            assert!(
                (actual - fallback).abs() < 0.1,
                "missing asset should explicitly fall back"
            );
        }
    }
}

fn scratch() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "op-r280-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&path).unwrap();
    path
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wire_path(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn browser_font_mention_uses_actual_document_family_without_installing_it() {
    let mut host = WidgetHostNative::new();
    let state = staged_state();
    let faces = op_host_services::doc_io::browser_fonts::document_families(&state.browser_fonts);
    assert_eq!(faces, [FAMILY]);
    assert!(host.replace_editor_state(state));
    let state = host.editor_state_mut();
    state.editor_ui.enter_chat_tab();
    let sources = &mut state.editor_ui.chat_mention_sources;
    sources.attach_file = true;
    sources.document_fonts = Some(std::sync::Arc::new(faces));
    state.chat.expand();
    state.chat.focus_input_at_end(1);
    state.chat.insert_input_text("Use this family ", 2);
    state.chat.insert_input_text("@", 3);
    state.chat.insert_input_text(FAMILY, 4);
    let tree = host.accessibility_tree_update(1_200.0, 800.0);
    let choice = tree
        .nodes
        .iter()
        .find(|(id, node)| {
            op_editor_ui::accessibility_regions::is_chat_mention_suggestion(id.0)
                && node.label() == Some(FAMILY)
        })
        .expect("the active design offers its embedded family")
        .0;
    assert!(host.apply_a11y_action(choice.0, false));
    let chat = &mut host.editor_state_mut().chat;
    assert!(chat.begin_send());
    assert_eq!(
        chat.take_pending_turn().unwrap().context.font_families,
        [FAMILY]
    );
    assert!(!jian_skia::list_families()
        .iter()
        .any(|font| font.family == FAMILY));
}

#[test]
fn browser_font_portability_saves_copies_and_reopens_in_fresh_profile() {
    let root = Scratch(scratch());
    let original = root.0.join("original.op");
    let mut state = staged_state();
    assert!(
        std::fs::read_dir(&root.0).unwrap().next().is_none(),
        "staging did not write a file"
    );
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state.clone()));
    let mut backend = NativeBackend::with_dpi(1.0);
    check_real_widths(&mut host, &mut backend, [true, true]);
    // No same-process bleed, even with the same authored aliases and a warmed backend.
    assert!(host.replace_editor_state(EditorState::from_document(state.doc.clone())));
    check_real_widths(&mut host, &mut backend, [false, false]);
    let mut saves = SaveSession::new();
    assert_eq!(
        saves.enqueue(&state, 1, original.clone(), true, None),
        EnqueueOutcome::Started
    );
    saves.wait_next().unwrap().result.unwrap();
    let saved = wire_path(&original);
    let table = &saved["browserFontAssets"];
    assert_eq!(table["version"], 1);
    assert_eq!(table["assets"].as_object().unwrap().len(), 2);
    assert!(!saved.to_string().contains("__op_browser_font_"));

    // A repeat write does not accumulate copies and does not touch the profile.
    let _ = saves.enqueue(&state, 1, original.clone(), false, None);
    saves.wait_next().unwrap().result.unwrap();
    assert_eq!(saved, wire_path(&original));
    assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 1);

    state = load_desktop_editor_state_with_report(&original, Locale::EnUs)
        .unwrap()
        .state;
    assert!(!state.is_dirty());
    let pen_target = root.0.join("Not portable.pen");
    assert!(op_host_services::doc_io::save_to_path(&state, &pen_target).is_err());
    assert!(!pen_target.exists(), "unsupported targets are not written");
    let moved = root.0.join("clean-location");
    std::fs::create_dir(&moved).unwrap();
    let save_as = moved.join("Save As.op");
    let _ = saves.enqueue_clean_bound_op_save_as(
        &state,
        1,
        original.clone(),
        save_as.clone(),
        true,
        None,
    );
    saves.wait_next().unwrap().result.unwrap();
    assert_eq!(*table, wire_path(&save_as)["browserFontAssets"]);
    assert_eq!(
        saved,
        wire_path(&original),
        "Save As must not modify its source"
    );
    let relocated = moved.join("Renamed copied file.op");
    std::fs::copy(&save_as, &relocated).unwrap();
    std::fs::remove_file(&save_as).unwrap();
    std::fs::remove_file(&original).unwrap();
    let mut broken = saved.clone();
    let [(_, _, regular), _] = text_samples(&state);
    let id = browser_fonts::reference(regular).unwrap().0;
    broken["browserFontAssets"]["assets"]
        .as_object_mut()
        .unwrap()
        .remove(id);
    std::fs::write(
        moved.join("Missing regular.op"),
        serde_json::to_vec(&broken).unwrap(),
    )
    .unwrap();
    broken.as_object_mut().unwrap().remove("browserFontAssets");
    std::fs::write(
        moved.join("No table.op"),
        serde_json::to_vec(&broken).unwrap(),
    )
    .unwrap();

    let output = Command::new(std::env::current_exe().unwrap())
        .args(["browser_font_portability_cold_editor", "--nocapture"])
        .env(CHILD_ENV, &moved)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "cold editor:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("cold Browser font checks complete"));
    if let Some(path) = std::env::var_os("OP_R280_SAMPLE_OP") {
        std::fs::copy(relocated, path).unwrap();
    }
}

#[test]
fn browser_font_portability_cold_editor() {
    let Some(root) = std::env::var_os(CHILD_ENV).map(PathBuf::from) else {
        return;
    };
    let profile = root.join("new-profile");
    op_config_store::configure_user_root(profile.clone()).unwrap();
    assert!(std::fs::read_dir(&profile).unwrap().next().is_none());
    assert!(!jian_skia::list_families()
        .iter()
        .any(|entry| entry.family == FAMILY));
    let mut path = None;
    let mut host = WidgetHostNative::new();
    let mut backend = NativeBackend::with_dpi(1.0);
    for (name, present) in [
        ("Renamed copied file.op", [true, true]),
        ("Missing regular.op", [false, true]),
        ("No table.op", [false, false]),
    ] {
        assert!(crate::persistence::open_path(
            &mut host,
            root.join(name),
            &mut path,
            None
        ));
        assert_eq!(
            has_missing_assets(host.editor_state()),
            !present.into_iter().all(|value| value)
        );
        if !present[0] {
            let toast = host
                .editor_state()
                .editor_ui
                .editor_toast
                .as_ref()
                .expect("visible fallback warning");
            assert!(toast.i18n_key.contains("Browser font assets are missing"));
        }
        check_real_widths(&mut host, &mut backend, present);
    }
    let id = text_samples(host.editor_state())[0].0.clone();
    assert!(host.editor_state_mut().apply(EditorCommand::SetNodeText {
        node_id: id,
        text: "BABA".into()
    }));
    assert!(!profile.join("fonts").exists());
    assert!(!jian_skia::list_families()
        .iter()
        .any(|entry| entry.family == FAMILY));
    println!("cold Browser font checks complete");
}

#[test]
fn browser_font_portability_full_capture_and_undo() {
    let mut state = EditorState::new();
    let (frame, faces, incomplete) = stage(FULL, &mut state.browser_fonts);
    assert_eq!(faces, 5, "includes original synthetic WOFF and WOFF2");
    assert!(incomplete, "opaque/CORS resources still report fallback");
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    assert!(insert_editable(&mut state, &scene, frame).is_some());
    let authored = state.doc.clone();
    assert!(state.undo());
    assert_eq!(
        state.browser_fonts.len(),
        5,
        "undo does not lose unsaved bytes"
    );
    assert!(state.browser_fonts.referenced_in(&state.doc).is_empty());
    assert!(state.redo());
    assert_eq!(state.doc, authored);
    assert_eq!(state.browser_fonts.referenced_in(&state.doc).len(), 5);
}
