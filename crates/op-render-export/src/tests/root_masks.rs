use super::{decode_rgba, pixel_at};
use crate::test_support::{filled_rect, scene_with};
use crate::{render_node_on_page_raster_bytes, render_page_raster_bytes, RasterFormat};
use op_editor_ui::Color;

#[test]
fn page_raster_keeps_top_level_mask_scope() {
    let red = Color {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    let blue = Color {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 1.0,
    };
    let mut mask = filled_rect("mask", 0.0, 0.0, 32.0, 32.0, Color::BLACK);
    mask.is_mask = true;
    let scene = scene_with(vec![
        filled_rect("front", 0.0, 0.0, 64.0, 32.0, red),
        mask,
        filled_rect("back", 0.0, 0.0, 64.0, 32.0, blue),
    ]);

    let page = scene.active_page().unwrap();
    let bytes = render_page_raster_bytes(page, RasterFormat::Png, 1.0).unwrap();
    let pixels = decode_rgba(&bytes);
    assert_eq!(pixel_at(&pixels, 16, 16), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&pixels, 48, 16), [0, 0, 255, 255]);

    let bytes = render_node_on_page_raster_bytes(page, "mask", RasterFormat::Png, 1.0).unwrap();
    assert_eq!(pixel_at(&decode_rgba(&bytes), 16, 16), [0, 0, 0, 255]);
}

#[test]
fn pen_dev_parity_fixture_resolves_and_renders() {
    let source = include_str!("../../tests/fixtures/pen-dev-parity.op");
    let parsed = jian_ops_schema::load_str(source).expect("parse the editable parity fixture");
    let state = op_editor_core::EditorState::from_document(parsed.value);
    let scene = op_pen_loader::editor_state_to_layout_scene(&state);
    let page = scene.active_page().expect("effects page");
    for id in [
        "layer-blur-sample",
        "backdrop-sample",
        "backdrop-vector",
        "shadow-sample",
        "root-mask",
        "nested-mask",
    ] {
        assert!(
            page.find(id).is_some(),
            "missing editable fixture node {id}"
        );
    }

    let bytes = render_page_raster_bytes(page, RasterFormat::Png, 1.0).unwrap();
    let pixels = decode_rgba(&bytes);
    assert_eq!((pixels.0, pixels.1), (640, 400));
    assert_eq!(pixel_at(&pixels, 560, 50), [247, 163, 74, 255]);
    assert_eq!(pixel_at(&pixels, 514, 50), [16, 21, 34, 255]);
}
