//! File SVG for the same editable path/ellipse fixture used in the browser replay.

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use std::{fs, path::PathBuf};

use op_editor_core::{ExportFormat, Locale, NodeId};
use op_host_services::doc_io::{load_editor_state, load_editor_state_from_source};
use op_host_services::export::{
    export_editor_state, export_editor_state_to_path, EditorExportScope, ExportError,
};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../op-render-export/tests/fixtures/r39-blur-shapes.op")
}

#[test]
fn configured_files_keep_both_vector_sources_and_their_filter_spaces() {
    let mut state = load_editor_state(&fixture(), Locale::EnUs).unwrap();
    state.editor_ui.export_format = ExportFormat::Svg;
    let scope = EditorExportScope::Configured;
    for (filename, selected, effects) in [
        ("desktop-page.svg", None, 2),
        ("desktop-board.svg", Some("shapes-board"), 2),
        ("desktop-ellipse.svg", Some("ellipse-blur"), 1),
    ] {
        if let Some(id) = selected {
            state.set_single_selection(NodeId::new(id));
        }
        let svg = if let Some(output) = std::env::var_os("OP_R39_SVG_RECEIPTS") {
            let file = PathBuf::from(output).join(filename);
            export_editor_state_to_path(&state, &scope, &file).unwrap();
            fs::read_to_string(file).unwrap()
        } else {
            let artifact = export_editor_state(&state, &scope).unwrap();
            assert_eq!(artifact.mime_type, "image/svg+xml");
            String::from_utf8(artifact.bytes).unwrap()
        };
        assert_eq!(svg.matches("<feGaussianBlur ").count(), effects);
        assert!(!svg.contains("<image") && !svg.contains("href="));
        assert!(svg.contains("x=\"325\" y=\"123\" width=\"156\" height=\"126\""));
        assert!(svg.contains("<ellipse id=\"ellipse-blur\""));
        if effects == 1 {
            // R42 isolates this direct blurred ellipse, retaining its full halo.
            assert!(svg.contains("viewBox=\"325 123 156 126\""), "{svg}");
            assert!(!svg.contains("<path") && !svg.contains("url(#ancestor-clip-"));
        } else {
            assert!(svg.contains("x=\"52\" y=\"82\" width=\"188\" height=\"150\""));
            assert!(
                svg.contains("<path id=\"path-blur\"") && svg.contains("<path id=\"plain-path\"")
            );
            assert!(svg.contains("<ellipse id=\"zero-ellipse\""));
            assert_eq!(svg.contains("id=\"page-only\""), selected.is_none());
            assert!(svg.find("id=\"ellipse-blur\"").unwrap() < svg.find("id=\"overlay\"").unwrap());
        }
    }
}

#[test]
fn native_backdrop_and_elliptical_arc_remain_explicit_errors() {
    let source = fs::read_to_string(fixture()).unwrap();
    for (document, message) in [
        (
            source.replacen("\"blur\"", "\"background_blur\"", 1),
            "backdrop sampling on ellipse-blur",
        ),
        (
            source.replacen("\"sweepAngle\": 360", "\"sweepAngle\": 210", 1),
            "Layer Blur outline on ellipse-blur",
        ),
    ] {
        let mut state = load_editor_state_from_source(&document, Locale::EnUs).unwrap();
        state.editor_ui.export_format = ExportFormat::Svg;
        assert!(matches!(
            export_editor_state(&state, &EditorExportScope::Configured),
            Err(ExportError::SvgSerialize(error)) if error.contains(message)
        ));
    }
}
