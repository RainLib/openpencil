//! Exercise the native File SVG path and typed fallback without an OS picker.

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use std::{fs, path::PathBuf};

use op_editor_core::{ExportFormat, Locale, NodeId};
use op_host_services::doc_io::{load_editor_state, load_editor_state_from_source};
use op_host_services::export::{
    export_editor_state, export_editor_state_to_path, EditorExportScope, ExportError,
};

const FILE: &str = "../op-render-export/tests/fixtures/r35-layer-blur.op";

#[test]
fn native_file_keeps_layer_blur_vector_and_includes_its_halo() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FILE);
    let mut state = load_editor_state(&path, Locale::EnUs).unwrap();
    state.editor_ui.export_format = ExportFormat::Svg;
    let scope = EditorExportScope::Configured;

    for (receipt, selected, effects) in [
        ("desktop-page.svg", None, 2),
        ("desktop-board.svg", Some("blur-board"), 2),
        ("desktop-leaf.svg", Some("small-blur"), 1),
    ] {
        if let Some(id) = selected {
            state.set_single_selection(NodeId::new(id));
        }
        let svg = match std::env::var_os("OP_R35_SVG_RECEIPTS") {
            Some(output) => {
                let file = PathBuf::from(output).join(receipt);
                export_editor_state_to_path(&state, &scope, &file).unwrap();
                fs::read_to_string(file).unwrap()
            }
            None => {
                let artifact = export_editor_state(&state, &scope).unwrap();
                assert_eq!(artifact.mime_type, "image/svg+xml");
                String::from_utf8(artifact.bytes).unwrap()
            }
        };
        assert_eq!(svg.matches("<feGaussianBlur ").count(), effects);
        assert!(!svg.contains("<image"));
        assert!(svg.contains("x=\"171\" y=\"121\" width=\"108\" height=\"72\""));
        assert!(svg.contains("<feGaussianBlur stdDeviation=\"3\""));
        if selected == Some("small-blur") {
            assert!(svg.contains("viewBox=\"171 121 108 72\""), "{svg}");
            assert!(!svg.contains("wide-blur") && !svg.contains("plain-path"));
        } else {
            assert!(svg.contains("x=\"361.75\" y=\"131.75\" width=\"158.5\" height=\"118.5\""));
            assert!(svg.contains("<feGaussianBlur stdDeviation=\"7.75\""));
            assert!(svg.contains("<path id=\"plain-path\"") && svg.contains("id=\"zero-blur\""));
            assert_eq!(svg.contains("page-only"), selected.is_none());
            assert!(svg.find("id=\"wide-blur\"").unwrap() < svg.find("id=\"overlay\"").unwrap());
        }
    }
}

#[test]
fn native_backdrop_blur_keeps_the_existing_file_diagnostic() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FILE);
    let source = fs::read_to_string(path)
        .unwrap()
        .replacen("\"blur\"", "\"background_blur\"", 1);
    let mut state = load_editor_state_from_source(&source, Locale::EnUs).unwrap();
    state.editor_ui.export_format = ExportFormat::Svg;
    assert!(matches!(
        export_editor_state(&state, &EditorExportScope::Configured),
        Err(ExportError::SvgSerialize(message)) if message.contains("backdrop sampling on wide-blur")
    ));
}
