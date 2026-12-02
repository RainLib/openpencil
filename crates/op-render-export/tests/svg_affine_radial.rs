//! Same imported edit model, vector export, and native Skia pixels.

use op_editor_core::EditorState;
use op_render_export::{render_page_rgba, RasterRgba};
use serde_json::Value;

const SOURCE: &str = include_str!("../../../docs/testing/r258-svg-complex/complex-paint.svg");
const RECEIPT: &str = include_str!("../../../docs/testing/r258-svg-complex/reference.json");
const PROBES: [(&str, u32, u32); 8] = [
    ("radialCenter", 56, 50),
    ("radialLeft", 20, 50),
    ("radialTop", 56, 20),
    ("radialFar", 91, 50),
    ("focusNear", 130, 46),
    ("focusCenter", 156, 52),
    ("rotateA", 234, 34),
    ("rotateB", 260, 57),
];

fn import(source: &str) -> EditorState {
    let mut state = EditorState::new();
    let mut next = 1;
    assert!(state.import_svg_named(&mut next, source, (0.0, 0.0), Some("complex.svg")) > 0);
    state
}

fn anchor(image: &RasterRgba, rgba: [u8; 4]) -> (u32, u32) {
    let index = image
        .pixels
        .chunks_exact(4)
        .position(|pixel| pixel.iter().zip(rgba).all(|(a, b)| a.abs_diff(b) <= 2))
        .unwrap_or_else(|| panic!("missing {rgba:?} at {}×{}", image.width, image.height))
        as u32;
    (index % image.width, index / image.width)
}

fn origin(image: &RasterRgba, dpr: u32) -> (i32, i32) {
    let a = anchor(image, [7, 147, 127, 255]);
    let b = anchor(image, [111, 51, 188, 255]);
    assert_eq!((b.0 - a.0, b.1 - a.1), (306 * dpr, 190 * dpr));
    (a.0 as i32 - 2 * dpr as i32, a.1 as i32 - 2 * dpr as i32)
}

fn sample(image: &RasterRgba, origin: (i32, i32), dpr: u32, x: u32, y: u32) -> [u8; 4] {
    let row = u32::try_from(origin.1 + (y * dpr) as i32).unwrap();
    let col = u32::try_from(origin.0 + (x * dpr) as i32).unwrap();
    let offset = ((row * image.width + col) * 4) as usize;
    image.pixels[offset..offset + 4].try_into().unwrap()
}

#[test]
fn svg_affine_radial_matches_pen_pixels_and_stays_vector_on_export_and_reimport() {
    let state = import(SOURCE);
    let saved = serde_json::to_string(&state.doc).unwrap();
    let reopened = EditorState::from_document(jian_ops_schema::load_str(&saved).unwrap().value);
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&reopened);
    let reference: Value = serde_json::from_str(RECEIPT).unwrap();
    let svg = op_editor_ui::svg_export::serialize_file_svg(scene.clone(), None, |_| {
        panic!("this editable SVG does not require a bitmap")
    })
    .unwrap();
    assert_eq!(svg.matches("<radialGradient ").count(), 3);
    assert_eq!(svg.matches("gradientTransform=\"matrix(").count(), 3);
    assert!(!svg.contains("<image"));
    let reimported = import(&svg);
    let vector_again = op_pen_loader::editor_state_to_active_page_export_layout_scene(&reimported);

    let capture = std::env::var_os("OPENPENCIL_SVG_AFFINE_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &capture {
        std::fs::write(dir.join("vector-roundtrip.svg"), &svg).unwrap();
    }
    for dpr in [1, 2] {
        let initial = render_page_rgba(scene.active_page().unwrap(), dpr as f32).unwrap();
        let second = render_page_rgba(vector_again.active_page().unwrap(), dpr as f32).unwrap();
        if let Some(dir) = &capture {
            for (stem, image) in [("initial", &initial), ("roundtrip", &second)] {
                let file =
                    std::fs::File::create(dir.join(format!("native-{stem}-{dpr}x.png"))).unwrap();
                let mut encoder = png::Encoder::new(file, image.width, image.height);
                encoder.set_color(png::ColorType::Rgba);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&image.pixels)
                    .unwrap();
            }
        }
        let start = origin(&initial, dpr);
        let reopened_start = origin(&second, dpr);
        for (name, x, y) in PROBES {
            let actual = sample(&initial, start, dpr, x, y);
            let via_svg = sample(&second, reopened_start, dpr, x, y);
            let expected_rgb = reference["pen"]["frames"][0]["pixels"][name]
                .as_array()
                .unwrap();
            assert_eq!(actual[3], 255, "{name} must be an opaque paint");
            for c in 0..3 {
                let expected = expected_rgb[c].as_u64().unwrap() as u8;
                assert!(
                    actual[c].abs_diff(expected) <= 6,
                    "{dpr}x {name}: {actual:?} != {expected_rgb:?}"
                );
                assert!(
                    actual[c].abs_diff(via_svg[c]) <= 2,
                    "{name}: {actual:?} != {via_svg:?} after SVG reimport"
                );
            }
        }
    }
}
