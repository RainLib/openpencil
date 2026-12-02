//! Native Skia probes for the same editable document used in the GPU editor.

use super::{decode_rgba, pixel_at};
use crate::{render_node_raster_bytes, render_page_raster_bytes, RasterFormat};
use op_editor_ui::layout_scene::LayoutScene;
use op_pen_loader::editor_state_to_layout_scene;

const SOURCE: &str = include_str!("../../tests/fixtures/pen-dev-mask-export.op");
const BOARD: [u8; 4] = [16, 34, 64, 255];
const CONTAINER: [u8; 4] = [35, 69, 58, 255];
type Image = (i32, i32, Vec<u8>);

fn layout(source: &str) -> LayoutScene {
    let doc = op_pen_loader::load_canonical(source).unwrap().value;
    editor_state_to_layout_scene(&op_editor_core::EditorState::from_document(doc))
}

fn render(scene: &LayoutScene, scale: f32) -> Image {
    decode_rgba(
        &render_page_raster_bytes(scene.active_page().unwrap(), RasterFormat::Png, scale).unwrap(),
    )
}

fn expect_color(image: &Image, scale: f32, x: f32, y: f32, expected: [u8; 4], label: &str) {
    let actual = pixel_at(
        image,
        (x * scale).floor() as i32,
        (y * scale).floor() as i32,
    );
    assert!(
        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
        "{label} at ({x}, {y}) scale {scale}: {actual:?} vs {expected:?}"
    );
}

fn nested_world(x: f32, y: f32) -> (f32, f32) {
    let (sin, cos) = 13_f32.to_radians().sin_cos();
    let (dx, dy) = (x - 72.0, y - 83.0);
    (272.0 - (cos * dx - sin * dy), 107.0 + sin * dx + cos * dy)
}

#[test]
fn root_masks_use_effected_alpha_luminance_and_stroked_vector_geometry() {
    let scene = layout(SOURCE);
    for scale in [1.0, 2.0] {
        let image = render(&scene, scale);
        assert_eq!(
            (image.0, image.1),
            ((384.0 * scale) as i32, (240.0 * scale) as i32)
        );
        for (x, y, color, label) in [
            (
                30.,
                56.,
                [100, 35, 60, 255],
                "0.75 alpha from shader * 0.5 node opacity",
            ),
            (76., 56., BOARD, "zero shader alpha even inside mask bounds"),
            (30., 112., [34, 135, 82, 255], "half opaque white"),
            (62., 112., [25, 85, 73, 255], "half opaque gray"),
            (96., 112., BOARD, "luma black exposes only board"),
            (
                29.,
                173.,
                [247, 163, 74, 255],
                "Vector ignores nonzero fill and node alpha",
            ),
            (
                13.,
                174.,
                [247, 163, 74, 255],
                "ordinary centered stroke extends Vector coverage",
            ),
            (56., 176., BOARD, "even-odd hole, beyond the stroke"),
            (24., 155., BOARD, "outside the stroke"),
        ] {
            expect_color(&image, scale, x, y, color, label);
        }
    }
}

#[test]
fn nested_masks_share_clip_transform_group_opacity_and_local_backdrop() {
    let scene = layout(SOURCE);
    for scale in [1.0, 2.0] {
        let image = render(&scene, scale);
        if scale == 1.0 {
            let edge = pixel_at(&image, 335, 106);
            assert!(
                (54..143).contains(&edge[0]),
                "the rotated rectangular Luminance clip needs partial coverage: {edge:?}"
            );
        }
        for (x, y, color, label) in [
            (
                38.,
                28.,
                [159, 14, 26, 255],
                "Alpha run samples preceding red",
            ),
            (
                80.,
                28.,
                [6, 14, 179, 255],
                "opaque Alpha path must not sample parent green",
            ),
            (134., 28., CONTAINER, "Alpha clips after shader ran"),
            (
                26.,
                78.,
                [159, 148, 64, 255],
                "Luminance white under group opacity",
            ),
            (
                103.,
                78.,
                [98, 108, 61, 255],
                "Luminance gray under group opacity",
            ),
            (
                6.,
                78.,
                CONTAINER,
                "clipContent limits the Luminance source",
            ),
            (
                33.,
                124.,
                [159, 90, 26, 255],
                "Vector run samples preceding orange",
            ),
            (
                103.,
                139.,
                [159, 14, 179, 255],
                "Vector run does not sample parent green",
            ),
            (
                14.,
                155.,
                [159, 14, 179, 255],
                "Vector backdrop does not reflect clipped-out orange back into the frame",
            ),
            (58., 138., CONTAINER, "Vector donut hole"),
            (-6., 128., BOARD, "parent clip discards masked overflow"),
        ] {
            let (x, y) = nested_world(x, y);
            expect_color(&image, scale, x, y, color, label);
        }
    }
}

#[test]
fn clipped_corner_cannot_be_reflected_back_into_a_mask_run() {
    let scene = layout(
        r##"{
      "version": "1.1", "children": [{
        "type":"frame","id":"board","width":100,"height":100,"layout":"none",
        "clipContent":true,"cornerRadius":20,"fill":[{"type":"solid","color":"#101010"}],
        "children":[
          {"type":"rectangle","id":"glass","x":40,"y":35,"width":24,"height":24,"effects":[{
            "type":"shader",
            "sksl":"uniform shader tex;half4 main(float2 p){half4 c=tex.eval(p-float2(40,35));return c.a>0.5?c:half4(0,0,1,1);}",
            "uniforms":{"tex":{"source":"backdrop"}}
          }]},
          {"type":"rectangle","id":"outside","width":5,"height":5,
           "fill":[{"type":"solid","color":"#FF0000"}]},
          {"type":"rectangle","id":"mask","width":80,"height":80,"maskType":"vector",
           "fill":[{"type":"solid","color":"#FFFFFF"}]}
        ]
      }]
    }"##,
    );
    assert_eq!(pixel_at(&render(&scene, 1.0), 42, 37), [0, 0, 255, 255]);
}

#[test]
fn still_export_keeps_only_the_requested_backdrop_context() {
    let scene = layout(SOURCE);
    let page = render(&scene, 1.0);
    let selected =
        |id| decode_rgba(&render_node_raster_bytes(&scene, id, RasterFormat::Png, 1.0).unwrap());
    let board = selected("effect-board");
    assert_eq!((board.0, board.1), (384, 240));
    assert_eq!(
        pixel_at(&board, 30, 56),
        BOARD,
        "root mask siblings are outside the frame"
    );
    assert_eq!(
        pixel_at(&page, 50, 219),
        [64, 34, 16, 255],
        "whole page includes frame backdrop"
    );
    assert_eq!(
        pixel_at(&board, 50, 219),
        [64, 34, 16, 255],
        "frame selection keeps internal backdrop"
    );
    let glass = selected("backdrop-sample");
    assert_eq!((glass.0, glass.1), (96, 22));
    assert_eq!(
        pixel_at(&glass, 34, 9),
        [0, 255, 255, 255],
        "isolated subject has transparent backdrop"
    );
    assert_eq!(
        pixel_at(&glass, 0, 0)[3],
        0,
        "shape clip survives selected export"
    );
}

#[test]
fn selected_raster_crop_does_not_cut_off_mirrored_child_overflow() {
    let scene = layout(
        r##"{
      "version":"1.1", "children":[{"type":"frame","id":"board","width":200,"height":100,
      "layout":"none", "children":[{"type":"rectangle","id":"mirror","x":60,"y":20,
      "width":32,"height":30,"flipX":true,"fill":[{"type":"solid","color":"#00FF00"}],
      "children":[{"type":"rectangle","id":"overflow","x":40,"y":5,"width":8,"height":12,
      "fill":[{"type":"solid","color":"#FF8000"}]}]}]}]
    }"##,
    );
    let image =
        decode_rgba(&render_node_raster_bytes(&scene, "mirror", RasterFormat::Png, 1.0).unwrap());
    assert_eq!((image.0, image.1), (48, 30));
    assert_eq!(pixel_at(&image, 4, 10), [255, 128, 0, 255]);
    assert_eq!(pixel_at(&image, 36, 10), [0, 255, 0, 255]);
}

#[test]
fn unsupported_vector_geometry_is_not_silently_unmasked() {
    let mut doc: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
    doc["pages"][0]["children"][5] = serde_json::json!({
        "type": "text", "id": "vector-text", "maskType": "vector",
        "x": 16, "y": 160, "width": 80, "height": 32, "content": "glyph mask",
        "fill": [{"type": "solid", "color": "#FFFFFF"}]
    });
    let image = render(&layout(&doc.to_string()), 1.0);
    assert_eq!(pixel_at(&image, 29, 173), BOARD);
    assert_eq!(pixel_at(&image, 13, 174), BOARD);
    assert_ne!(
        pixel_at(&image, 30, 112),
        BOARD,
        "only the unsupported run is empty"
    );
}

#[test]
fn an_open_svg_stroke_only_vector_mask_does_not_fill_its_bounds() {
    let mut doc: serde_json::Value = serde_json::from_str(SOURCE).unwrap();
    let mask = &mut doc["pages"][0]["children"][5];
    mask["d"] = serde_json::json!("M0 0 H80 V32");
    mask.as_object_mut().unwrap().remove("fill");
    let image = render(&layout(&doc.to_string()), 1.0);
    assert_eq!(pixel_at(&image, 116, 180), BOARD, "not its bounds");
    assert_eq!(
        pixel_at(&image, 53, 175),
        BOARD,
        "not an implicitly closed polygon"
    );
    assert_eq!(
        pixel_at(&image, 50, 161),
        [247, 163, 74, 255],
        "stroke remains a mask"
    );
}

#[test]
fn svg_keeps_ordinary_paths_and_rejects_unrepresentable_composites() {
    let scene = layout(SOURCE);
    let svg =
        String::from_utf8(crate::render_node_svg_bytes(&scene, "motion-chip").unwrap()).unwrap();
    assert!(svg.contains("<path") && svg.contains("M0 4 L30 0 L36 7 L7 16 Z"));
    assert!(!svg.contains("<image"));
    let textures = crate::render_node_svg_bytes(&scene, "backdrop-sample").unwrap_err();
    assert!(
        textures.to_string().contains("shader textures or effects"),
        "{textures}"
    );

    let mut masks_only = scene;
    // A mask-only scene needs its own diagnostic even when no texture stages
    // caused preflight to fail earlier.
    let page = masks_only.pages.first_mut().unwrap();
    page.children
        .retain(|n| n.id != "effect-board" && n.id != "root-mask");
    let masks = crate::render_svg_bytes(&masks_only).unwrap_err();
    assert!(
        masks.to_string().contains("root-luma is a sibling mask"),
        "{masks}"
    );
    let svg = crate::render_node_svg_bytes(&masks_only, "root-vector").unwrap();
    assert!(String::from_utf8(svg).unwrap().contains("<path"));
}
