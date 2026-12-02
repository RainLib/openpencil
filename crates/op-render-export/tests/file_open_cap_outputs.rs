//! Actual configured File writers, with exact exclusions for legacy crop,
//! effects, masks, and non-segments.

use op_editor_core::{EditorState, ExportFormat, NodeId};
use op_render_export::{
    export_editor_state, export_editor_state_to_path, render_node_on_page_raster_bytes,
    render_page_raster_bytes, EditorExportScope, RasterFormat,
};
use serde_json::{json, Value};
use skia_safe::{image::CachingHint, AlphaType, ColorType, Data, Image, ImageInfo};
use std::path::PathBuf;

const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/editor-open-cap-geometry.op");
const PATH: &str = "/pages/0/children/0/children/0";
const LINE: &str = "/pages/0/children/0/children/1";

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}

fn state(value: &Value, format: ExportFormat, scale: f32) -> EditorState {
    let mut state = EditorState::from_document(
        op_pen_loader::load_canonical(&value.to_string())
            .unwrap()
            .value,
    );
    state.editor_ui.export_format = format;
    state.editor_ui.export_scale = scale;
    state
}

fn file(state: &EditorState) -> Vec<u8> {
    export_editor_state(state, &EditorExportScope::Configured)
        .unwrap()
        .bytes
}

fn red(png: &Image, x: i32, y: i32) -> u8 {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut rgba = [0_u8; 4];
    assert!(png.read_pixels(&info, &mut rgba, 4, (x, y), CachingHint::Disallow));
    rgba[0]
}

#[test]
fn whole_file_caps_stay_inside_existing_frame_and_are_not_double_painted() {
    let out = std::env::var_os("OPENPENCIL_R56_FILE_DIR").map(PathBuf::from);
    if let Some(out) = &out {
        std::fs::create_dir_all(out).unwrap();
    }
    let artifact = |state: &EditorState, name: &str| {
        if let Some(out) = &out {
            let path = out.join(name);
            export_editor_state_to_path(state, &EditorExportScope::Configured, &path).unwrap();
            std::fs::read(path).unwrap()
        } else {
            file(state)
        }
    };
    for (cap, corners) in [
        ("none", [255, 255]),
        ("round", [127, 255]),
        ("square", [127, 127]),
    ] {
        let mut value = fixture();
        for path in [PATH, LINE] {
            value.pointer_mut(path).unwrap()["stroke"]["cap"] = json!(cap);
        }
        value.pointer_mut(PATH).unwrap()["stroke"]["fill"][0]["opacity"] = json!(0.5);
        for scale in [1, 2] {
            let mut state = state(&value, ExportFormat::Png, scale as f32);
            let png = Image::from_encoded(Data::new_copy(&artifact(
                &state,
                &format!("file-{cap}-{scale}x.png"),
            )))
            .unwrap();
            assert_eq!((png.width(), png.height()), (252 * scale, 240 * scale));
            let at = |x, y| red(&png, x * scale, y * scale);
            assert_eq!(
                [at(42, 56), at(40, 66)],
                corners,
                "outside endpoint {cap} {scale}x"
            );
            for x in [50, 51, 55, 150, 191] {
                assert_eq!(at(x, 56), 127, "single alpha band at {x}");
            }
            assert_eq!(at(36, 56), 255);
            assert!(!state.history.can_undo());
            let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
            let page = scene.active_page().unwrap();
            let outlines =
                op_pen_loader::CanvasStrokeGeometry::for_whole_page_output(&state.doc, 0, page);
            state.editor_ui.export_format = ExportFormat::Svg;
            let svg = String::from_utf8(artifact(&state, &format!("file-{cap}.svg"))).unwrap();
            assert!(svg.contains("viewBox=\"-16 -16 284 272\""));
            assert!(!svg.contains("<image"));
            for id in ["r56-line", "r56-path"] {
                let path = &outlines.open_segment(page.find(id).unwrap()).unwrap().path;
                assert!(svg.contains(&format!("<path id=\"{id}\" d=\"{path}\"")));
            }
        }
    }
}

#[test]
fn old_png_and_svg_crop_is_exact_for_a_selected_path_or_frame() {
    let mut value = fixture();
    for path in [PATH, LINE] {
        value.pointer_mut(path).unwrap()["stroke"]["cap"] = json!("square");
    }
    let mut state = state(&value, ExportFormat::Png, 2.0);
    for id in ["r56-path", "r56-line", "r56-board"] {
        state.set_single_selection(NodeId::new(id));
        state.editor_ui.export_format = ExportFormat::Png;
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
        let page = scene.active_page().unwrap();
        assert_eq!(
            file(&state),
            render_node_on_page_raster_bytes(page, id, RasterFormat::Png, 2.0).unwrap()
        );
        state.editor_ui.export_format = ExportFormat::Svg;
        assert_eq!(
            file(&state),
            op_editor_ui::svg_export::serialize_file_svg(scene, Some(id), |_| panic!("no bitmap"))
                .unwrap()
                .into_bytes()
        );
    }
}

#[test]
fn unsupported_caps_do_not_change_file_png_or_the_existing_svg_plan() {
    let mut source = fixture();
    source.pointer_mut(PATH).unwrap()["stroke"]["cap"] = json!("square");
    for other in [
        LINE,
        "/pages/0/children/0/children/3",
        "/pages/0/children/0/children/4",
        "/pages/0/children/0/children/5",
    ] {
        source.pointer_mut(other).unwrap()["stroke"]
            .as_object_mut()
            .unwrap()
            .remove("cap");
    }
    for (node, field, value) in [
        (PATH, "x", json!(3)), // Square crosses the actual clipping Frame.
        (PATH, "rotation", json!(22)),
        (PATH, "fill", json!([{"type":"solid","color":"#010203"}])),
        (PATH, "closed", json!(true)),
        (PATH, "d", json!("M0 0L30 0L50 50")),
        (PATH, "d", json!("M0 0C10 0 40 0 50 0")),
        (PATH, "effects", json!([{"type":"blur","radius":4}])),
        ("/pages/0/children/0", "clipContent", json!(false)),
        (
            "/pages/0/children/0",
            "effects",
            json!([{"type":"blur","radius":4}]),
        ),
        ("/pages/0/children/0/children/2", "maskType", json!("alpha")),
        (
            "/pages/0/children/0/children/3",
            "effects",
            json!([{"type":"background_blur","radius":4}]),
        ),
        (
            "/pages/0/children/0/children/0/stroke",
            "dashPattern",
            json!([3, 6]),
        ),
        (
            "/pages/0/children/0/children/0/stroke",
            "align",
            json!("inside"),
        ),
        (
            "/pages/0/children/0/children/0/stroke",
            "thickness",
            json!([8, 9, 10, 11]),
        ),
    ] {
        let mut value_doc = source.clone();
        value_doc.pointer_mut(node).unwrap()[field] = value;
        let mut state = state(&value_doc, ExportFormat::Png, 2.0);
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
        let page = scene.active_page().unwrap();
        assert_eq!(
            file(&state),
            render_page_raster_bytes(page, RasterFormat::Png, 2.0).unwrap(),
            "old PNG for {node}/{field}"
        );
        state.editor_ui.export_format = ExportFormat::Svg;
        let old =
            op_editor_ui::svg_export::serialize_file_svg(scene, None, |_| panic!("no bitmap"));
        let now = export_editor_state(&state, &EditorExportScope::Configured);
        // SVG's independent preflight can reject a mask or effect. It
        // must behave identically to the old serializer in either case.
        match old {
            Ok(svg) => assert_eq!(
                now.unwrap().bytes,
                svg.as_bytes(),
                "old SVG for {node}/{field}"
            ),
            Err(e) => assert!(now.unwrap_err().to_string().contains(&e.to_string())),
        }
    }
}
