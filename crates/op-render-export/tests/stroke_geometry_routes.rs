//! Scene-only APIs must not silently opt in to the editor-authored joins.
//! The File action and static editor Play take explicit projections in R52.

use op_editor_core::EditorState;
use op_render_export::{render_page_raster_bytes, RasterFormat};
use serde_json::{json, Value};

const SOURCE: &str = include_str!("../../../docs/testing/fixtures/editor-stroke-join-geometry.op");

fn output(join: &str, cap: &str) -> (Vec<u8>, String, op_editor_ui::layout_scene::LayoutScene) {
    let mut source: Value = serde_json::from_str(SOURCE).unwrap();
    let children = &mut source["pages"][0]["children"][0]["children"];
    children[1]["stroke"]["join"] = json!(join);
    children[3]["stroke"]["cap"] = json!(cap);
    let state = EditorState::from_document(
        jian_ops_schema::load_str(&source.to_string())
            .unwrap()
            .value,
    );
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
    let png =
        render_page_raster_bytes(scene.active_page().unwrap(), RasterFormat::Png, 2.0).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let svg = op_editor_ui::svg_export::serialize_file_svg(scene, None, |_| {
        panic!("plain SVG needs no bitmap patch")
    })
    .unwrap();
    assert!(svg.contains("stroke-width=\"24\""));
    let play = op_pen_loader::pen_document_to_layout_scene_for_preview(
        &state.doc,
        &state.doc,
        true,
        &Default::default(),
        0,
    );
    (png, svg, play)
}

#[test]
fn scene_only_png_svg_and_raw_preview_projection_keep_legacy_stroke_geometry() {
    let (png, svg, play) = output("miter", "none");
    for (join, cap) in [("round", "round"), ("bevel", "square")] {
        let (other_png, other_svg, other_play) = output(join, cap);
        assert_eq!(other_png, png, "scene-only PNG route remains unchanged");
        assert_eq!(other_svg, svg, "scene-only SVG route remains unchanged");
        assert_eq!(
            other_play, play,
            "Play scene still lacks a Join/Cap projection"
        );
    }
}
