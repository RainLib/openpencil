//! Reopenable configured File SVG exports for the R42 clip-control fixture.

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use op_editor_core::{EditorState, ExportFormat, Locale, NodeId};
use op_host_services::doc_io::{load_editor_state, load_editor_state_from_source};
use op_host_services::export::{
    export_editor_state, export_editor_state_to_path, EditorExportScope, ExportError,
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../op-render-export/tests/fixtures/r42-svg-leaf-isolation.op")
}

fn export(state: &EditorState, name: &str) -> String {
    let scope = EditorExportScope::Configured;
    if let Some(output) = std::env::var_os("OP_R42_SVG_RECEIPTS") {
        let file = PathBuf::from(output).join(format!("desktop-{name}.svg"));
        export_editor_state_to_path(state, &scope, &file).unwrap();
        fs::read_to_string(file).unwrap()
    } else {
        let artifact = export_editor_state(state, &scope).unwrap();
        assert_eq!(artifact.mime_type, "image/svg+xml");
        String::from_utf8(artifact.bytes).unwrap()
    }
}

fn fixture_json() -> Value {
    serde_json::from_str(&fs::read_to_string(fixture()).unwrap()).unwrap()
}

fn from_fixture_json(doc: &Value, selected: &str) -> EditorState {
    let mut state = load_editor_state_from_source(&doc.to_string(), Locale::EnUs).unwrap();
    state.editor_ui.export_format = ExportFormat::Svg;
    state.set_single_selection(NodeId::new(selected));
    state
}

#[test]
fn native_file_isolates_inside_and_crossing_leaves_but_not_the_frame() {
    let mut state = load_editor_state(&fixture(), Locale::EnUs).unwrap();
    state.editor_ui.export_format = ExportFormat::Svg;
    let page = export(&state, "page");
    assert!(page.contains("clip-path=\"url(#clip-") && page.contains("id=\"page-only\""));
    state.set_single_selection(NodeId::new("clip-frame"));
    let frame = export(&state, "frame");
    assert!(frame.contains("clip-path=\"url(#clip-") && !frame.contains("page-only"));
    for (id, view, shape) in [
        ("plain-inside", "120 100 72 40", "rx=\"10\""),
        ("plain-cross", "315 101 80 52", "rx=\"12\""),
        (
            "glow-inside",
            "175 155 105 86",
            "<feGaussianBlur stdDeviation=\"5\"",
        ),
        (
            "glow-cross",
            "287 175 96 85",
            "<feGaussianBlur stdDeviation=\"5\"",
        ),
    ] {
        state.set_single_selection(NodeId::new(id));
        let svg = export(&state, id);
        assert!(svg.contains(&format!("viewBox=\"{view}\"")), "{svg}");
        assert!(svg.contains(shape), "{svg}");
        assert!(
            !svg.contains("clipPath") && !svg.contains("<image"),
            "{svg}"
        );
    }
}

#[test]
fn native_rotated_ancestor_still_transforms_isolated_leaf_and_halo() {
    let mut doc = fixture_json();
    doc["children"][0]["rotation"] = json!(-25);
    for (id, name, size) in [
        ("plain-cross", "plain-rot", (80.0, 52.0)),
        ("glow-cross", "glow-rot", (96.0, 85.0)),
    ] {
        let svg = export(&from_fixture_json(&doc, id), name);
        let matrix = svg
            .split_once("<g transform=\"matrix(")
            .unwrap()
            .1
            .split(')')
            .next()
            .unwrap();
        let matrix: Vec<f32> = matrix
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        assert!(!svg.contains("clipPath"));
        let view: Vec<f32> = svg
            .split_once("viewBox=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        let (sin, cos) = 25f32.to_radians().sin_cos();
        assert!((matrix[0] - cos).abs() < 1e-6 && (matrix[1] + sin).abs() < 1e-6);
        assert!(
            (view[2] - (size.0 * cos + size.1 * sin)).abs() < 0.001,
            "{svg}"
        );
        assert!(
            (view[3] - (size.0 * sin + size.1 * cos)).abs() < 0.001,
            "{svg}"
        );
    }
}

#[test]
fn native_leaf_isolation_does_not_reinterpret_a_mask_or_backdrop_as_a_clip() {
    let mut backdrop = fixture_json();
    backdrop["children"][0]["children"][2]["effects"][0]["type"] = json!("background_blur");
    let mut masked = fixture_json();
    masked["children"][0]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "type": "rectangle", "id": "sibling-mask", "maskType": "alpha",
            "x": 212, "y": 18, "width": 46, "height": 76,
            "fill": [{"type": "solid", "color": "#000000"}]
        }));
    for (source, selected, diagnostic) in [
        (backdrop, "glow-cross", "backdrop sampling on glow-cross"),
        (masked, "plain-cross", "sibling mask"),
    ] {
        let state = from_fixture_json(&source, selected);
        assert!(matches!(
            export_editor_state(&state, &EditorExportScope::Configured),
            Err(ExportError::SvgSerialize(message)) if message.contains(diagnostic)
        ));
    }
}
