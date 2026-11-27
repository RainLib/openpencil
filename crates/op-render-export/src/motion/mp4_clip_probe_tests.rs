//! An identical matrix, colour and operation sequence on both Skia builds.
//! This is an isolation probe, never an input to either product MP4.

use std::fs;
use std::path::PathBuf;

use skia_safe::{
    surfaces, AlphaType, ClipOp, Color, ColorSpace, ColorType, ImageInfo, Matrix, Paint, RRect,
    Rect, Surface,
};

#[test]
#[ignore = "writes clip/composite isolation pixels to OP_MP4_ATTRIBUTION_DIR"]
fn capture_native_mp4_clip_probe() {
    let p: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/mp4-clip-probe.json")).unwrap();
    let dir = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    let size: (i32, i32) = serde_json::from_value(p["size"].clone()).unwrap();
    let info = ImageInfo::new(
        size,
        ColorType::RGBA8888,
        AlphaType::Premul,
        ColorSpace::new_srgb(),
    );
    let rgb = |key: &str| {
        let [r, g, b]: [u8; 3] = serde_json::from_value(p[key].clone()).unwrap();
        Color::from_rgb(r, g, b)
    };
    let rect = |key: &str| {
        let [l, t, r, b]: [f32; 4] = serde_json::from_value(p[key].clone()).unwrap();
        Rect::new(l, t, r, b)
    };
    let scalar = |key: &str| p[key].as_f64().unwrap() as f32;
    let matrix: [f32; 9] = serde_json::from_value(p["matrix"].clone()).unwrap();
    let mut offscreen = surfaces::raster(&info, None, None).unwrap();
    let mut board = surfaces::raster(&info, None, None).unwrap();
    let canvas = offscreen.canvas();
    canvas.clear(Color::TRANSPARENT);
    canvas.concat(Matrix::new_identity().set_9(&matrix));
    let clip = RRect::new_rect_xy(rect("clipLtrb"), scalar("radius"), scalar("radius"));
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_color(rgb("layerRgb"));
    canvas.draw_rrect(clip, &paint);
    canvas.clip_rrect(clip, ClipOp::Intersect, true);
    paint.set_color(rgb("subjectRgb"));
    canvas.draw_rect(rect("subjectLtrb"), &paint);
    save_raster(&dir, "native-clip-probe.rgba", &mut offscreen);

    let canvas = board.canvas();
    canvas.clear(rgb("boardRgb"));
    let mut paint = Paint::default();
    paint.set_alpha_f(scalar("opacity"));
    canvas.draw_image(offscreen.image_snapshot(), (0.0, 0.0), Some(&paint));
    save_raster(&dir, "native-composite-probe.rgba", &mut board);
}

fn save_raster(dir: &std::path::Path, name: &str, surface: &mut Surface) {
    let width = surface.width() as usize;
    let pixmap = surface.peek_pixels().unwrap();
    assert_eq!(pixmap.color_type(), ColorType::RGBA8888);
    assert_eq!(pixmap.row_bytes(), 4 * width);
    fs::write(dir.join(name), pixmap.bytes().unwrap()).unwrap();
}
