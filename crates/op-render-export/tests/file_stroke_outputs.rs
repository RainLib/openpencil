//! Dedicated File opt-in and byte-exact legacy boundary checks.

use op_editor_core::{EditorState, ExportFormat, NodeId};
use op_render_export::{
    export_editor_state, render_node_on_page_raster_bytes, render_page_raster_bytes,
    EditorExportScope, RasterFormat,
};
use serde_json::{json, Value};
use skia_safe::{image::CachingHint, AlphaType, ColorType, Data, Image, ImageInfo};

const SOURCE: &str = include_str!("../../../docs/testing/fixtures/editor-stroke-join-geometry.op");

fn state(source: Value, format: ExportFormat, scale: f32) -> EditorState {
    let mut state = EditorState::from_document(
        op_pen_loader::load_canonical(&source.to_string())
            .unwrap()
            .value,
    );
    state.editor_ui.export_format = format;
    state.editor_ui.export_scale = scale;
    state
}

fn display_alpha(image: &Image, scale: i32, x: i32, y: i32) -> u8 {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut rgba = [0; 4];
    assert!(image.read_pixels(
        &info,
        &mut rgba,
        4,
        (x * scale, y * scale),
        CachingHint::Disallow
    ));
    rgba[3]
}

#[test]
fn translucent_center_join_has_a_closed_clear_hole_in_real_file_png() {
    for (join, corner) in [("miter", 128), ("round", 0), ("bevel", 0)] {
        for scale in [1, 2] {
            let state = state(
                json!({"version":"1.1","children":[{
                    "type":"rectangle","id":"ring","x":20,"y":20,"width":64,"height":46,
                    "stroke":{"align":"center","thickness":20,"join":join,
                        "fill":[{"type":"solid","color":"#304056","opacity":0.5}]}
                }]}),
                ExportFormat::Png,
                scale as f32,
            );
            let doc = state.doc.clone();
            let png = export_editor_state(&state, &EditorExportScope::Configured).unwrap();
            let image = Image::from_encoded(Data::new_copy(&png.bytes)).unwrap();
            assert_eq!((image.width(), image.height()), (84 * scale, 66 * scale));
            assert_eq!(display_alpha(&image, scale, 1, 1), corner);
            for (x, y) in [(42, 3), (3, 33), (80, 33), (42, 62)] {
                assert_eq!(
                    display_alpha(&image, scale, x, y),
                    128,
                    "not double-painted"
                );
            }
            for (x, y) in [(42, 33), (22, 22), (61, 43)] {
                assert_eq!(
                    display_alpha(&image, scale, x, y),
                    0,
                    "the inner hole is transparent"
                );
            }
            assert_eq!(state.doc, doc);
            assert!(!state.history.can_undo());
        }
    }
}

#[test]
fn local_files_never_use_the_whole_page_join_projection() {
    let mut source: Value = serde_json::from_str(SOURCE).unwrap();
    source["pages"][0]["children"][0]["children"][1]["stroke"]["join"] = json!("bevel");
    let mut state = state(source, ExportFormat::Png, 2.0);
    for id in ["r50-join", "r50-board"] {
        state.set_single_selection(NodeId::new(id));
        state.editor_ui.export_format = ExportFormat::Png;
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
        let page = scene.active_page().unwrap();
        assert_eq!(
            export_editor_state(&state, &EditorExportScope::Configured)
                .unwrap()
                .bytes,
            render_node_on_page_raster_bytes(page, id, RasterFormat::Png, 2.0).unwrap(),
        );
        state.editor_ui.export_format = ExportFormat::Svg;
        assert_eq!(
            export_editor_state(&state, &EditorExportScope::Configured)
                .unwrap()
                .bytes,
            op_editor_ui::svg_export::serialize_file_svg(scene, Some(id), |_| panic!("no patches"))
                .unwrap()
                .into_bytes(),
        );
    }
}

#[test]
fn masked_effect_and_non_centered_strokes_keep_exact_old_file_png() {
    let check = |source: Value| {
        let state = state(source, ExportFormat::Png, 2.0);
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
        let page = scene.active_page().unwrap();
        assert_eq!(
            export_editor_state(&state, &EditorExportScope::Configured)
                .unwrap()
                .bytes,
            render_page_raster_bytes(page, RasterFormat::Png, 2.0).unwrap(),
        );
    };
    let mut source: Value = serde_json::from_str(SOURCE).unwrap();
    let target = "/pages/0/children/0/children/1";
    // This is the rectangle fallback check. R56 independently projects
    // eligible open caps, so leave the unrelated control unauthored here.
    source["pages"][0]["children"][0]["children"][3]["stroke"]
        .as_object_mut()
        .unwrap()
        .remove("cap");
    source.pointer_mut(target).unwrap()["stroke"]["join"] = json!("bevel");
    for (group, key, value) in [
        ("/stroke", "align", json!("inside")),
        ("/stroke", "align", json!("outside")),
        ("/stroke", "thickness", json!(0)),
        ("/stroke", "thickness", json!(140)),
        ("/stroke", "thickness", json!([12, 18, 18, 12])),
        ("/stroke", "dashPattern", json!([5, 3])),
        ("", "cornerRadius", json!(10)),
        ("", "effects", json!([{"type":"blur","radius":6}])),
    ] {
        let mut changed = source.clone();
        changed.pointer_mut(&format!("{target}{group}")).unwrap()[key] = value;
        check(changed);
    }
    let mut no_join = source.clone();
    no_join.pointer_mut(target).unwrap()["stroke"]
        .as_object_mut()
        .unwrap()
        .remove("join");
    check(no_join);
    let mut parent_blur = source.clone();
    parent_blur["pages"][0]["children"][0]["effects"] = json!([{"type":"blur","radius":8}]);
    check(parent_blur);
    let mut mask = source.clone();
    mask["pages"][0]["children"][0]["children"][2]["maskType"] = json!("alpha");
    check(mask);
    source["pages"][0]["children"][0]["children"][2]["effects"] =
        json!([{"type":"background_blur","radius":8}]);
    check(source);
}
