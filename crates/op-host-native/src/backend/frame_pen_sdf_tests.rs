//! Real Skia raster draws and raw F16 sample checks. Production only returns
//! an owned image. The test reads its pixels, with identical input/output
//! ImageInfo, to distinguish signed data from clamped or color-managed RGB.

use super::*;
use crate::backend::NativeBackend;
use op_editor_ui::layout_scene::{NodeKind, SceneNode};
use op_editor_ui::pen_sdf::LocalRect;
use serde_json::Value;
use skia_safe::image::CachingHint;
use skia_safe::{surfaces, ClipOp, Color, Color4f, ColorSpace, PictureRecorder, Rect};

#[cfg(all(target_os = "macos", feature = "gl-host"))]
#[path = "frame_pen_sdf_gl_mac_tests.rs"]
mod mac_gl;

const CROP: LocalRect = LocalRect {
    origin: [0.0, 0.0],
    size: [64.0, 48.0],
};
const PRIMARY: LocalRect = LocalRect {
    origin: [6.0, 8.0],
    size: [24.0, 29.0],
};
const EXACT: [f32; 4] = [0.0; 4];
const ALPHA_1X: [f32; 4] = [0.05, 0.01, 0.01, 0.0];
const ALPHA_2X: [f32; 4] = [0.002, 0.002, 0.002, 0.0];

fn witness() -> Value {
    serde_json::from_str(include_str!(
        "../../../../docs/testing/r224-sdf-kernels/witness.json"
    ))
    .unwrap()
}

fn active() -> Surface {
    surfaces::raster(
        &ImageInfo::new(
            (20, 18),
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        ),
        None,
        None,
    )
    .unwrap()
}

fn tile(density: f32) -> FieldTile {
    FieldTile::new(CROP, density).unwrap()
}

#[derive(Clone, Copy)]
enum Mask {
    Composite { left_shift: f32 },
    DifferenceClip,
    Empty,
}

fn mask(density: i32, ink: [f32; 3], kind: Mask) -> Image {
    let size = (64 * density, 48 * density);
    let info = match kind {
        // Geometry fallback is real Alpha8, distinct from an RGBA capture.
        Mask::DifferenceClip => ImageInfo::new_a8(size),
        _ => ImageInfo::new(
            size,
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        ),
    };
    let mut surface = surfaces::raster(&info, None, None).unwrap();
    let canvas = surface.canvas();
    canvas.clear(Color::TRANSPARENT);
    canvas.scale((density as f32, density as f32));
    let [r, g, b] = ink;
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    let mut draw = |bounds: Rect, opacity| {
        paint.set_color4f(Color4f::new(r, g, b, opacity), None);
        canvas.draw_rect(bounds, &paint);
    };
    match kind {
        Mask::Composite { left_shift } => {
            draw(Rect::new(6.0 + left_shift, 8.0, 30.0, 37.0), 1.0);
            draw(Rect::new(41.0, 5.0, 58.0, 19.0), 0.75);
            draw(Rect::new(41.0, 30.0, 58.0, 43.0), 0.25);
        }
        Mask::DifferenceClip => {
            canvas.clip_rect(
                Rect::new(12.0, 15.0, 24.0, 30.0),
                Some(ClipOp::Difference),
                Some(true),
            );
            draw(Rect::new(6.0, 8.0, 30.0, 37.0), 1.0);
        }
        Mask::Empty => {}
    }
    surface.image_snapshot()
}

fn half_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((bits >> 10) & 31);
    let fraction = f32::from(bits & 1023) / 1024.0;
    match exp {
        0 => sign * fraction * 2.0_f32.powi(-14),
        31 if fraction == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        _ => sign * (1.0 + fraction) * 2.0_f32.powi(exp - 15),
    }
}

#[derive(PartialEq, Debug)]
struct Pixels {
    width: usize,
    texels: Vec<[f32; 4]>,
}

impl Pixels {
    fn read(image: &Image) -> Self {
        assert_eq!(image.color_type(), ColorType::RGBAF16);
        assert_eq!(image.alpha_type(), AlphaType::Premul);
        assert!(
            !image.is_texture_backed(),
            "this check is strictly Skia raster"
        );
        let info = image.image_info();
        let width = image.width() as usize;
        let height = image.height() as usize;
        let mut half = vec![0_u16; width * height * 4];
        assert!(image.read_pixels(info, &mut half, width * 8, (0, 0), CachingHint::Disallow));
        let texels: Vec<_> = half
            .chunks_exact(4)
            .map(|chunks| std::array::from_fn(|i| half_to_f32(chunks[i])))
            .collect();
        assert!(texels
            .iter()
            .all(|v| v.iter().all(|x| x.is_finite()) && v[3] == 1.0));
        Self { width, texels }
    }

    fn at(&self, [x, y]: [usize; 2]) -> [f32; 4] {
        assert!(x < self.width);
        self.texels[y * self.width + x]
    }

    fn compare(&self, label: &str, xy: [usize; 2], expected: [f32; 4], tolerances: [f32; 4]) {
        let actual = self.at(xy);
        for channel in 0..4 {
            assert!(
                (actual[channel] - expected[channel]).abs() <= tolerances[channel],
                "{label} at {xy:?}: {actual:?} vs {expected:?}, limits {tolerances:?}"
            );
        }
    }

    fn compare_witness(&self, data: &Value, key: &str, tolerances: [f32; 4]) {
        for (xy, expected) in data[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (&row[0], &row[1]))
        {
            self.compare(
                key,
                std::array::from_fn(|i| xy[i].as_u64().unwrap() as usize),
                std::array::from_fn(|i| expected[i].as_f64().unwrap() as f32),
                tolerances,
            );
        }
    }
}

fn authored_fill_node() -> SceneNode {
    let mut node = SceneNode::leaf("authored-ring", NodeKind::Path);
    node.bounds = op_editor_ui::Rect::xywh(91.0, -37.0, 64.25, 48.5);
    // The two SVG contours have the same winding. Only the actual even-odd
    // painter treats the interior as empty.
    node.svg_path = Some("M0 0 H64.25 V48.5 H0 Z M15.5 12.25 H48.25 V36.75 H15.5 Z".into());
    node.even_odd_fill = true;
    node.composite_opacity = 0.02;
    node.fill = None;
    node
}

fn assert_authored_ring_field(plan: &FillSdfPlan<'_>, pixels: &Pixels) {
    let placement = plan.coverage_to_pixels();
    let sample = |x: f32, y: f32| {
        pixels.at([
            (x * placement.scale[0]).floor() as usize,
            (y * placement.scale[1]).floor() as usize,
        ])
    };
    let left_band = sample(9.5, 24.5);
    let right_band = sample(55.5, 24.5);
    let hole = sample(31.5, 24.5);
    assert!(left_band[0] > 3.0 && right_band[0] > 3.0 && hole[0] < -8.0,
        "the actual authored ring, not the bounds, ink or destination clip: {left_band:?}, {right_band:?}, {hole:?}");
    assert!(sample(13.5, 24.5)[0] > 0.0 && sample(17.5, 24.5)[0] < 0.0);
}

#[test]
fn pen_fill_plan_raster_uses_the_real_compound_path_and_exact_local_scale() {
    let mut target = active();
    let canvas = target.canvas();
    canvas.clear(Color::MAGENTA);
    canvas.translate((2.0, -3.0)).rotate(29.0, None);
    canvas.clip_rect(Rect::from_xywh(1.0, 1.0, 2.0, 2.0), None, Some(true));
    let matrix = canvas.local_to_device_as_3x3();
    let clip = canvas.device_clip_bounds();
    let mut inner = NativeBackend::with_dpi(3.0);
    let mut frame = NativeFrameBackend::new(&mut inner, canvas);
    let mut effects = PenSdfEffects::default();
    let node = authored_fill_node();
    for (dpr, expected) in [(1.0, [65, 49]), (2.0, [129, 97])] {
        let plan = FillSdfPlan::for_vector(&node, dpr).unwrap();
        assert!(plan.analytic().is_none());
        assert_ne!(
            plan.coverage_to_pixels().scale[0],
            plan.coverage_to_pixels().scale[1]
        );
        let field = frame.materialize_pen_fill(&plan, &mut effects).unwrap();
        assert_eq!(field.tile().pixels(), expected);
        assert_authored_ring_field(&plan, &Pixels::read(field.image()));
    }
    let mut rect = node.clone();
    rect.kind = NodeKind::Rect;
    rect.svg_path = None;
    let plan = FillSdfPlan::for_vector(&rect, 2.0).unwrap();
    assert!(plan.analytic().is_some());
    let field = frame.materialize_pen_fill(&plan, &mut effects).unwrap();
    assert!(Pixels::read(field.image()).at([63, 47])[0] > 20.0);
    assert_eq!(canvas.local_to_device_as_3x3(), matrix);
    assert_eq!(canvas.device_clip_bounds(), clip);
    assert_eq!(
        target
            .image_snapshot()
            .peek_pixels()
            .unwrap()
            .get_color((3, 3)),
        Color::MAGENTA
    );
}

#[test]
fn r222_analytic_raster_at_1x_and_2x_uses_local_units_and_ignores_active_clip() {
    let mut active = active();
    let canvas = active.canvas();
    canvas.clear(Color::MAGENTA);
    canvas.scale((5.0, 3.0)).translate((120.0, -27.0));
    canvas.clip_rect(Rect::new(3.0, 4.0, 5.0, 6.0), None, Some(false));
    let caller_matrix = canvas.local_to_device_as_3x3();
    let caller_clip = canvas.device_clip_bounds();
    let data = witness();
    let mut effects = PenSdfEffects::default();
    for density in [1, 2] {
        let tile = tile(density as f32);
        let field = materialize(
            canvas,
            tile,
            PenSdfInput::Analytic(Geometry::Rect(PRIMARY)),
            &mut effects,
        )
        .unwrap();
        assert_eq!(field.tile(), tile);
        assert_eq!(
            field.image().dimensions(),
            skia_safe::ISize::new(64 * density, 48 * density)
        );
        let pixels = Pixels::read(field.image());
        pixels.compare_witness(&data, if density == 1 { "fill1x" } else { "fill2x" }, EXACT);
        if density == 2 {
            for (xy, value) in [
                ([11, 44], [-0.25, 0.5, 0.0, 1.0]),
                ([60, 44], [-0.25, -0.5, 0.0, 1.0]),
                ([36, 12], [-1.75, 0.0, -0.5, 1.0]),
                ([36, 78], [-2.25, 0.0, 0.5, 1.0]),
            ] {
                pixels.compare("2x analytic signed axes", xy, value, EXACT);
            }
        }
    }
    assert_eq!(canvas.local_to_device_as_3x3(), caller_matrix);
    assert_eq!(canvas.device_clip_bounds(), caller_clip);
    assert_eq!(
        active
            .image_snapshot()
            .peek_pixels()
            .unwrap()
            .get_color((2, 2)),
        Color::MAGENTA
    );
    assert_eq!(effects.effects.iter().flatten().count(), 1);
}

#[test]
fn r222_alpha_raster_is_rgb_independent_and_scales_without_changing_units() {
    let data = witness();
    let mut active = active();
    let mut effects = PenSdfEffects::default();
    let composite = Mask::Composite { left_shift: 0.0 };
    let black = mask(1, [0.0; 3], composite);
    let red = mask(1, [1.0, 0.0, 0.0], composite);
    let high = mask(2, [0.0; 3], composite);
    let mut render = |input, density| {
        materialize(
            active.canvas(),
            tile(density),
            PenSdfInput::Coverage(input),
            &mut effects,
        )
        .unwrap()
    };
    let preserved = render(&black, 1.0).into_image();
    let one = Pixels::read(&preserved);
    one.compare_witness(&data, "alpha1x", ALPHA_1X);
    assert_eq!(one, Pixels::read(render(&red, 1.0).image()));
    assert_eq!(
        one,
        Pixels::read(render(&high, 1.0).image()),
        "2x coverage is scaled to the entire 1x tile"
    );
    let two = Pixels::read(render(&high, 2.0).image());
    two.compare_witness(&data, "alpha2x", ALPHA_2X);
    let [left, gx, gy, _] = two.at([11, 44]);
    assert!(left < 0.0 && gx > 0.47 && gy.abs() < 0.01);
    let [right, gx, gy, _] = two.at([60, 44]);
    assert!(right < 0.0 && gx < -0.47 && gy.abs() < 0.01);
    let [top, gx, gy, _] = two.at([36, 12]);
    assert!(top < 0.0 && gx.abs() < 0.01 && gy < -0.47);
    let [bottom, gx, gy, _] = two.at([36, 78]);
    assert!(bottom < 0.0 && gx.abs() < 0.01 && gy > 0.47);
    assert!(two.at([98, 24])[0] > 0.0 && two.at([98, 72])[0] < 0.0);
    assert_eq!(
        Pixels::read(&preserved),
        one,
        "the owned field outlives ping/pong surfaces and subsequent runs"
    );
    assert_eq!(effects.effects.iter().flatten().count(), 5);
}

#[test]
fn r222_subpixel_alpha_and_difference_clip_keep_the_real_coverage() {
    let data = witness();
    let mut active = active();
    let mut cache = PenSdfEffects::default();
    for (kind, key) in [
        (Mask::Composite { left_shift: 0.25 }, "fractional1x"),
        (Mask::DifferenceClip, "hole1x"),
    ] {
        let coverage = mask(1, [0.0; 3], kind);
        let field = materialize(
            active.canvas(),
            tile(1.0),
            PenSdfInput::Coverage(&coverage),
            &mut cache,
        )
        .unwrap();
        Pixels::read(field.image()).compare_witness(&data, key, ALPHA_1X);
    }
    let blank = mask(1, [0.0; 3], Mask::Empty);
    let field = materialize(
        active.canvas(),
        tile(1.0),
        PenSdfInput::Coverage(&blank),
        &mut cache,
    )
    .unwrap();
    assert!(Pixels::read(field.image())
        .texels
        .iter()
        .all(|v| *v == [-80.0, 0.0, 0.0, 1.0]));
}

#[test]
fn r222_signed_child_samples_linearly_and_clamps_without_a_color_transform() {
    const SAMPLE: &str = r#"
uniform shader sdf;
half4 main(float2 p) {
    float x = p.x < 1.0 ? -2.0 : (p.x < 2.0 ? 6.0 : (p.x < 3.0 ? 29.5 : 10.5));
    return sdf.eval(float2(2.0 * x + 11.0, 22.5 - 7.0));
}"#;
    let mut root = active();
    let mut cache = PenSdfEffects::default();
    let field = materialize(
        root.canvas(),
        tile(1.0),
        PenSdfInput::Analytic(Geometry::Rect(PRIMARY)),
        &mut cache,
    )
    .unwrap();
    let matrix = Matrix::scale_translate((2.0, 1.0), (11.0, -7.0));
    let child = field.to_shader(Some(&matrix)).unwrap();
    let shader = RuntimeEffect::make_for_shader(SAMPLE, None)
        .unwrap()
        .make_shader(Data::new_empty(), &[child.into()], None)
        .unwrap();
    let mut output = surfaces::raster(
        &ImageInfo::new(
            (4, 1),
            ColorType::RGBAF16,
            AlphaType::Premul,
            ColorSpace::new_srgb_linear(),
        ),
        None,
        None,
    )
    .unwrap();
    assert_ne!(
        field.image().color_space(),
        output.image_info().color_space()
    );
    let mut paint = Paint::default();
    paint.set_blend_mode(BlendMode::Src).set_shader(shader);
    output.canvas().draw_paint(&paint);
    assert_eq!(
        Pixels::read(&output.image_snapshot()).texels,
        [
            [-5.5, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.5, -1.0, 0.0, 1.0],
            [4.5, 1.0, 0.0, 1.0],
        ]
    );
}

#[test]
fn capped_seed_target_keeps_the_full_range_and_packed_subpixels() {
    let tile = FieldTile::new(
        LocalRect {
            origin: [-11.0, -7.0],
            size: [2048.0, 6.0],
        },
        4.0,
    )
    .unwrap();
    assert_eq!(tile.pixels(), [1024, 3]);
    assert_eq!(tile.density(), 0.5);
    let mut root = active();
    let canvas = root.canvas();
    let mut coverage = canvas
        .new_surface(&ImageInfo::new_a8((1024, 3)), None)
        .unwrap();
    coverage.canvas().clear(Color::TRANSPARENT);
    let mut ink = Paint::default();
    ink.set_color(Color::WHITE);
    coverage
        .canvas()
        .draw_rect(Rect::new(1020.0, 0.0, 1024.0, 3.0), &ink);
    let coverage = coverage.image_snapshot();
    let coverage = raw_child(&coverage, FilterMode::Linear, MipmapMode::None, None).unwrap();
    let mut target = FieldTargets::new(canvas, tile).unwrap();
    let mut output = target.allocate(canvas).unwrap();
    let mut effects = PenSdfEffects::default();
    let shader = effects
        .shader(Pass::Seed, &tile.seed_uniforms(), &[coverage.into()])
        .unwrap();
    let seeds = target.draw(&mut output, shader, Pass::Seed).unwrap();
    let pixels = Pixels::read(&seeds);
    assert_eq!(pixels.at([1023, 1]), [1024.0, 1.0, 512.0, 1.0]);
    assert_eq!(pixels.at([0, 1]), [-1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn invalid_geometry_opaque_input_and_non_pixel_targets_fail_explicitly() {
    let mut active = active();
    let mut cache = PenSdfEffects::default();
    let invalid = Geometry::RoundRect {
        bounds: PRIMARY,
        radius: 13.0,
    };
    assert_eq!(
        materialize(
            active.canvas(),
            tile(1.0),
            PenSdfInput::Analytic(invalid),
            &mut cache
        )
        .unwrap_err(),
        PenSdfError::InvalidGeometry
    );
    let mut opaque = surfaces::raster(
        &ImageInfo::new((64, 48), ColorType::RGBA8888, AlphaType::Opaque, None),
        None,
        None,
    )
    .unwrap();
    opaque.canvas().clear(Color::WHITE);
    assert_eq!(
        materialize(
            active.canvas(),
            tile(1.0),
            PenSdfInput::Coverage(&opaque.image_snapshot()),
            &mut cache
        )
        .unwrap_err(),
        PenSdfError::InvalidCoverage
    );
    let mut recorder = PictureRecorder::new();
    let picture = recorder.begin_recording(Rect::new(0.0, 0.0, 64.0, 48.0), false);
    assert_eq!(
        materialize(
            picture,
            tile(1.0),
            PenSdfInput::Analytic(Geometry::Rect(PRIMARY)),
            &mut cache
        )
        .unwrap_err(),
        PenSdfError::IncompatibleSurface
    );
    assert!(cache.effects.iter().all(Option::is_none));
}
