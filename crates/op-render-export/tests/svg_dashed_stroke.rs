//! Editable SVG import -> Skia -> vector output -> reimport, against the measured dash bands.

use op_editor_core::{svg_import::SvgLinearPlacement, EditorState};
use op_render_export::{render_page_rgba, RasterRgba};

const SOURCE: &str = include_str!("../../../docs/testing/r258-svg-complex/complex-paint.svg");
const REFERENCE: &str = include_str!("../../../docs/testing/r258-svg-complex/reference.json");
const ORANGE: [u8; 4] = [242, 73, 25, 255];

fn imported(source: &str, placement: SvgLinearPlacement) -> EditorState {
    let mut state = EditorState::new();
    let count = state.import_svg_named_with_placement(
        &mut 1,
        source,
        (0.0, 0.0),
        Some("dashed.svg"),
        placement,
    );
    assert!(count > 0);
    state
}

fn close(actual: &[u8], expected: [u8; 4], tolerance: u8) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(a, b)| a.abs_diff(b) <= tolerance)
}

fn find_color(image: &RasterRgba, rgba: [u8; 4]) -> (i32, i32) {
    let index = image
        .pixels
        .chunks_exact(4)
        .position(|p| close(p, rgba, 1))
        .unwrap() as u32;
    ((index % image.width) as i32, (index / image.width) as i32)
}

fn origin(image: &RasterRgba, dpr: i32) -> (i32, i32) {
    let a = find_color(image, [7, 147, 127, 255]);
    let b = find_color(image, [111, 51, 188, 255]);
    assert_eq!((b.0 - a.0, b.1 - a.1), (306 * dpr, 190 * dpr));
    (a.0 - 2 * dpr, a.1 - 2 * dpr)
}

fn pixel(image: &RasterRgba, x: i32, y: i32) -> &[u8] {
    assert!(x >= 0 && y >= 0 && x < image.width as i32 && y < image.height as i32);
    let index = (y as usize * image.width as usize + x as usize) * 4;
    &image.pixels[index..index + 4]
}

fn dash_bands(image: &RasterRgba, dpr: i32) -> Vec<[f32; 2]> {
    let (start_x, start_y) = origin(image, dpr);
    let row = start_y + 112 * dpr;
    let mut bands = Vec::new();
    let mut open = None;
    for x in 12 * dpr..=145 * dpr {
        let covered = x < 145 * dpr && close(pixel(image, start_x + x, row), ORANGE, 3);
        if covered {
            open.get_or_insert(x);
        } else if let Some(first) = open.take() {
            bands.push([first as f32 / dpr as f32, x as f32 / dpr as f32]);
        }
    }
    bands
}

fn compare(actual: &[[f32; 2]], expected: &[[f32; 2]], tolerance: f32) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} != {expected:?}");
    for (a, b) in actual.iter().flatten().zip(expected.iter().flatten()) {
        assert!((a - b).abs() <= tolerance, "{actual:?} != {expected:?}");
    }
}

#[test]
fn pen_file_picker_and_standard_svg_keep_distinct_phases_through_vector_export() {
    let expected: serde_json::Value = serde_json::from_str(REFERENCE).unwrap();
    let capture = std::env::var_os("OPENPENCIL_SVG_DASH_CAPTURE").map(std::path::PathBuf::from);
    for (mode, placement) in [
        ("pen", SvgLinearPlacement::PenEndpoints),
        ("oracle", SvgLinearPlacement::SvgAppearance),
    ] {
        let state = imported(SOURCE, placement);
        let saved = serde_json::to_string(&state.doc).unwrap();
        let reopened = EditorState::from_document(jian_ops_schema::load_str(&saved).unwrap().value);
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&reopened);
        let svg = op_editor_ui::svg_export::serialize_file_svg(scene.clone(), None, |_| {
            panic!("the dashed stroke must stay vector")
        })
        .unwrap();
        assert!(svg.contains(
            r#"stroke-linecap="round" stroke-linejoin="bevel" stroke-dasharray="12 10""#
        ));
        assert_eq!(svg.contains(r#"stroke-dashoffset="3""#), mode == "oracle");
        let roundtrip = imported(&svg, SvgLinearPlacement::SvgAppearance);
        let vector_again =
            op_pen_loader::editor_state_to_active_page_export_layout_scene(&roundtrip);
        let expected: Vec<[f32; 2]> =
            serde_json::from_value(expected[mode]["dashAt112"].clone()).unwrap();
        if let Some(dir) = &capture {
            std::fs::write(dir.join(format!("{mode}-dashes.svg")), &svg).unwrap();
        }
        for dpr in [1, 2] {
            let initial = render_page_rgba(scene.active_page().unwrap(), dpr as f32).unwrap();
            let reopened =
                render_page_rgba(vector_again.active_page().unwrap(), dpr as f32).unwrap();
            let actual = dash_bands(&initial, dpr);
            compare(&actual, &expected, 1.0);
            compare(&dash_bands(&reopened, dpr), &actual, 0.5);
            if let Some(dir) = &capture {
                let path = dir.join(format!("{mode}-native-{dpr}x.png"));
                let mut encoder = png::Encoder::new(
                    std::fs::File::create(path).unwrap(),
                    initial.width,
                    initial.height,
                );
                encoder.set_color(png::ColorType::Rgba);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&initial.pixels)
                    .unwrap();
            }
        }
    }
}

#[test]
fn strokes_render_on_native_rect_oval_and_horizontal_anchor_geometry() {
    let source = r##"<svg width="320" height="204">
      <path d="M2 2H12V12H2Z" fill="#07937f"/><path d="M308 192H318V202H308Z" fill="#6f33bc"/>
      <g stroke="#f24919" fill="none" stroke-width="4" stroke-dasharray="12 10">
        <rect x="20" y="18" width="92" height="30"/>
        <circle cx="140" cy="35" r="17"/>
        <line x1="20" y1="70" x2="105" y2="70"/>
      </g>
      </svg>"##;
    let state = imported(source, SvgLinearPlacement::SvgAppearance);
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
    let image = render_page_rgba(scene.active_page().unwrap(), 2.0).unwrap();
    let (ox, oy) = origin(&image, 2);
    let ink = |x, y| close(pixel(&image, ox + x * 2, oy + y * 2), ORANGE, 3);
    assert!(ink(22, 18) && !ink(39, 18) && ink(44, 18));
    assert!(ink(22, 70) && !ink(38, 70) && ink(44, 70));
    // The circle starts at 3 o'clock, then proceeds clockwise through a dash,
    // a gap, and the next dash.
    assert!(ink(157, 38) && !ink(149, 49) && ink(138, 52));
}
