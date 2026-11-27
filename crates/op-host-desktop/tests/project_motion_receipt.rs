//! File-bound relative media through the desktop build's MP4 file pipeline.

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use std::{fs, path::PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine};
use op_editor_core::motion_export::{
    motion_export_choices, MotionExportBackground, MotionExportFormat, MotionExportRequest,
    MotionExportTrigger,
};
use op_editor_core::{Locale, NodeId};
use op_host_services::doc_io::{load_editor_state, project_images::load_project_images};
use op_host_services::export::{export_editor_state_to_path, EditorExportScope};
use serde_json::json;

const IMAGE_SRC: &str = "../素材/%E5%AE%9A%E4%BD%8D.png";

#[test]
#[ignore = "prepare the synthetic project and set OP_R26_MP4_RECEIPTS"]
fn desktop_granted_relative_images_reach_motion_export() {
    let receipts = PathBuf::from(std::env::var_os("OP_R26_MP4_RECEIPTS").unwrap());
    let project = receipts.join("fixture/project");
    let document = project.join("板/r26-relative-motion.op");
    let mut state = load_editor_state(&document, Locale::EnUs).unwrap();
    let board = NodeId::new("effect-board");
    state.selection.anchor = board.clone();
    state.selection.set = vec![board];
    assert_eq!(state.ui.active_page_index, 1);
    let clip = motion_export_choices(&state)
        .into_iter()
        .find(|choice| choice.trigger == MotionExportTrigger::Mount)
        .unwrap();
    assert_eq!(clip.duration_ms, Some(1_000));
    let scope = EditorExportScope::Motion(MotionExportRequest {
        root_id: clip.root_id,
        format: MotionExportFormat::Mp4,
        trigger: clip.trigger,
        fps: 12,
        scale: 1.0,
        duration_ms: None,
        repeat: true,
        background: MotionExportBackground::White,
        reduced_motion: Some(false),
    });

    // The same resolver used by the desktop's explicit project-folder picker.
    let granted = load_project_images(&state.doc, &document, Some(&project)).unwrap();
    let document_only = load_project_images(&state.doc, &document, None).unwrap();
    assert_eq!(granted.requested, 3); // shared image plus two out-of-grant decoys
    assert_eq!(document_only.requested, granted.requested);
    assert!(document_only.images.is_empty());
    assert!(
        load_project_images(&state.doc, &document, Some(&receipts.join("fixture/外部"))).is_err()
    );
    let bindings = granted.images.as_map().unwrap();
    let keys: Vec<_> = bindings.keys().collect();
    assert_eq!(keys, [IMAGE_SRC]);
    let uri = bindings[IMAGE_SRC].as_str();
    let png = STANDARD
        .decode(uri.strip_prefix("data:image/png;base64,").unwrap())
        .unwrap();
    assert_eq!(png, fs::read(project.join("素材/定位.png")).unwrap());

    fs::write(
        receipts.join("desktop-grants.json"),
        serde_json::to_string_pretty(&json!({
            "requested": granted.requested,
            "grantedKeys": keys,
            "nativePngBytes": png.len(),
            "documentOnlyKeys": [],
            "wrongDirectoryRefused": true,
        }))
        .unwrap(),
    )
    .unwrap();
    state.project_images = granted.images;
    export_editor_state_to_path(&state, &scope, &receipts.join("desktop-granted.mp4")).unwrap();

    state.project_images = document_only.images;
    export_editor_state_to_path(&state, &scope, &receipts.join("desktop-document-only.mp4"))
        .unwrap();
}
