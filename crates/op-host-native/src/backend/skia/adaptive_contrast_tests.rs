use super::*;
use crate::backend::NativeFrameBackend;
use op_editor_ui::RenderBackend;
use skia_safe::{surfaces, AlphaType, Color, ColorSpace, ColorType, ImageInfo, Surface};

// Rect-local ramp alongside the retained R96 geometry tests. Use the same
// half-coverage as an aligned grid arm, then an unequal fractional weight.
const MASK: &str = r#"
half4 main(float2 p) {
    return half4(p.y < 1.0 ? 0.5 : (p.y < 2.0 ? 0.4 : 0.0));
}
"#;

fn surface(width: i32, height: i32, color_space: ColorSpace) -> Surface {
    let info = ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Premul,
        color_space,
    );
    surfaces::raster(&info, None, None).expect("native Skia raster")
}

fn components(color: Color) -> [u8; 4] {
    [color.r(), color.g(), color.b(), color.a()]
}

fn near(actual: [u8; 4], expected: [u8; 4]) {
    let tolerance = if expected[3] == 255 { 1 } else { 2 };
    assert_eq!(actual[3], expected[3]);
    assert!(
        actual[..3]
            .iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= tolerance),
        "expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn native_adaptive_contrast_chooses_destination_tint_and_preserves_alpha() {
    let swatches = [
        ([0, 0, 0, 255], [19, 19, 19, 255]),
        ([117, 117, 117, 255], [127, 127, 127, 255]),
        ([118, 118, 118, 255], [109, 109, 109, 255]),
        ([127, 127, 127, 255], [117, 117, 117, 255]),
        ([207, 13, 204, 255], [211, 31, 208, 255]),
        ([132, 118, 20, 255], [122, 109, 19, 255]),
        ([255, 0, 0, 255], [236, 0, 0, 255]),
        ([0, 0, 255, 255], [19, 19, 255, 255]),
        ([200, 200, 200, 128], [185, 185, 185, 128]),
        ([0, 0, 0, 128], [19, 19, 19, 128]),
        ([0, 0, 0, 0], [0, 0, 0, 0]),
    ];
    for dpr in [1, 2] {
        let scale = dpr as f32;
        let mut raster = surface(18 * dpr, 8 * dpr, ColorSpace::new_srgb());
        let mut backend = NativeBackend::with_dpi(scale);
        let canvas = raster.canvas();
        canvas.clear(Color::TRANSPARENT);
        canvas.scale((scale, scale));
        for (n, ([r, g, b, a], _)) in swatches.into_iter().enumerate() {
            let paint = Paint::new(skia_safe::Color4f::from(Color::from_argb(a, r, g, b)), None);
            canvas.draw_rect(
                skia_safe::Rect::from_xywh(3.0 + n as f32, 2.0, 1.0, 4.0),
                &paint,
            );
        }
        let bounds = Rect::xywh(3.0, 3.0, swatches.len() as f32, 3.0);
        {
            let mut frame = NativeFrameBackend::new(&mut backend, canvas);
            assert!(frame.try_fill_adaptive_contrast_mask(bounds, MASK, &[], 0.15));
        }
        let image = raster.image_snapshot();
        let pixels = image.peek_pixels().expect("native inspection");
        let at = |n: i32, row: i32| components(pixels.get_color(((3 + n) * dpr, row * dpr)));
        for (n, (_, expected)) in swatches.into_iter().enumerate() {
            near(at(n as i32, 3), expected);
        }
        near(at(0, 4), [15, 15, 15, 255]);
        near(at(0, 5), [0, 0, 0, 255]);
        near(at(0, 2), [0, 0, 0, 255]);

        // A subsequent paint reuses the effects with a different opacity.
        {
            let mut frame = NativeFrameBackend::new(&mut backend, raster.canvas());
            assert!(frame.try_fill_adaptive_contrast_mask(bounds, MASK, &[], 0.05));
        }
        assert_eq!(backend.shader_compile_count(), 1);
        assert!(matches!(
            backend.adaptive_contrast_effect.as_ref(),
            Some(Ok(_))
        ));
    }
}

#[test]
fn native_adaptive_contrast_declines_before_touching_the_target() {
    let mut backend = NativeBackend::with_dpi(1.0);
    for (space, mask) in [
        (ColorSpace::new_srgb(), "not SkSL"),
        (ColorSpace::new_srgb_linear(), MASK),
    ] {
        let mut raster = surface(4, 4, space);
        raster.canvas().clear(Color::MAGENTA);
        let canvas = raster.canvas();
        let saved = canvas.save_count();
        {
            let mut frame = NativeFrameBackend::new(&mut backend, canvas);
            assert!(!frame.try_fill_adaptive_contrast_mask(
                Rect::xywh(0.0, 0.0, 4.0, 4.0),
                mask,
                &[],
                0.15,
            ));
        }
        assert_eq!(canvas.save_count(), saved);
        let image = raster.image_snapshot();
        let pixels = image.peek_pixels().expect("native inspection");
        assert_eq!(pixels.get_color((0, 0)), Color::MAGENTA);
        assert_eq!(pixels.get_color((3, 3)), Color::MAGENTA);
    }
}
