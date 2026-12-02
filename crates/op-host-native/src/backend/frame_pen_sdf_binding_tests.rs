//! An original GLSL probe consuming the real native fields and content
//! capture. No runtime child is replaced with a fixed test colour.

use super::*;
use crate::backend::NativeBackend;
use op_editor_core::pen_glsl::{self, ChildKind};
use op_editor_ui::pen_sdf::{FragmentDomain, LocalRect};
use skia_safe::{surfaces, Color4f, Rect};

const PROBE: &str = r#"
/** @resolution */ uniform vec2 screenSize;
/** @sdf */ uniform sampler2D contour;
/** @content */ uniform sampler2D objectInk;
void main() {
    ivec2 fieldExtent = textureSize(contour, 0);
    if (fieldExtent.x != 128 || fieldExtent.y != 96 || screenSize.x != 64.0 || screenSize.y != 48.0) {
        gl_FragColor = vec4(1.0, 0.0, 1.0, 1.0);
        return;
    }
    vec2 uv = gl_FragCoord.xy / screenSize;
    vec4 field = texture2D(contour, uv);
    vec4 objectColor = texture2D(objectInk, uv);
    gl_FragColor = vec4(field.r > 0.0 ? 1.0 : 0.0, objectColor.a, field.a, 1.0);
}
"#;

const ORIGIN: [f32; 2] = [92.0, 144.0];
const ZOOM: f32 = 4.0;

fn painter_rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_xywh(
        ORIGIN[0] + x * ZOOM,
        ORIGIN[1] + y * ZOOM,
        w * ZOOM,
        h * ZOOM,
    )
}

#[test]
fn detached_effect_binds_sdf_and_object_in_the_same_offset_logical_fragment() {
    let mut parent = surfaces::raster_n32_premul((20, 18)).unwrap();
    let active = parent.canvas();
    active.clear(Color::MAGENTA);
    active.clip_rect(Rect::from_wh(2.0, 3.0), None, None);
    active.translate((301.0, -179.0));
    active.rotate(33.0, None);

    let visual = LocalRect {
        origin: [-11.0, -7.0],
        size: [80.0, 60.0],
    };
    let domain = FragmentDomain::new([64.0, 48.0], visual).unwrap();
    let plan = domain.effect_capture(2.0).unwrap();
    let content = capture_content(active, plan, ORIGIN, ZOOM, |canvas| {
        let mut paint = Paint::default();
        for (x, y, w, h, alpha) in [
            (6.0, 8.0, 24.0, 29.0, 1.0),
            (41.0, 5.0, 17.0, 14.0, 0.75),
            (41.0, 30.0, 17.0, 13.0, 0.25),
            // A child extending left of the logical fragment rectangle.
            (-9.0, 19.0, 7.0, 18.0, 0.85),
        ] {
            paint.set_color4f(Color4f::new(0.1, 0.3, 0.8, alpha), None);
            canvas.draw_rect(painter_rect(x, y, w, h), &paint);
        }
    })
    .unwrap();
    assert_eq!((content.width(), content.height()), (160, 120));
    let binding = plan.field().unwrap();
    let field = materialize(
        active,
        binding.tile(),
        PenSdfInput::Coverage(&content),
        &mut PenSdfEffects::default(),
    )
    .unwrap();
    let program = pen_glsl::compile(PROBE).unwrap();
    let content_to_fragment = Matrix::scale_translate(
        (
            visual.size[0] / content.width() as f32,
            visual.size[1] / content.height() as f32,
        ),
        (visual.origin[0], visual.origin[1]),
    );
    let children = program
        .child_slots()
        .iter()
        .map(|slot| {
            let child = match slot.kind {
                ChildKind::GeneratedSdf => field.to_fragment_shader(binding).unwrap(),
                ChildKind::Texture { .. } => content
                    .to_shader(
                        (TileMode::Decal, TileMode::Decal),
                        SamplingOptions::new(FilterMode::Linear, MipmapMode::None),
                        &content_to_fragment,
                    )
                    .unwrap(),
            };
            (slot.slot.as_str(), child.into())
        })
        .collect();
    let resolution = domain.resolution();
    let extent = binding.virtual_extent().map(|n| n as f32);
    let extent_slot = program
        .generated_slots()
        .next()
        .unwrap()
        .extent_uniform
        .as_deref()
        .unwrap();
    let mut backend = NativeBackend::with_dpi(2.0);
    let compiled = backend
        .build_texture_shader(
            &program.sksl,
            &[("size", &resolution), (extent_slot, &extent)],
            children,
            &Matrix::scale_translate((ZOOM, ZOOM), (ORIGIN[0], ORIGIN[1])),
        )
        .expect("real native shader binder accepts the ordered generated and authored inputs");

    let painted = capture_content(active, plan, ORIGIN, ZOOM, |canvas| {
        let mut paint = Paint::default();
        paint.set_shader(compiled).set_blend_mode(BlendMode::Src);
        let [x, y] = visual.origin;
        let [w, h] = visual.size;
        canvas.draw_rect(painter_rect(x, y, w, h), &paint);
    })
    .unwrap();
    let pixels = painted.peek_pixels().unwrap();
    let position = |x: i32, y: i32| ((x + 11) * 2, (y + 7) * 2);
    for (x, y, expected) in [
        (12, 22, [255, 255, 255]),
        (49, 12, [255, 191, 255]),
        (49, 36, [0, 64, 255]),
        (-5, 27, [255, 217, 255]),
        (37, 27, [0, 0, 255]),
    ] {
        let c = pixels.get_color(position(x, y));
        for (actual, expected) in [c.r(), c.g(), c.b()].into_iter().zip(expected) {
            assert!(actual.abs_diff(expected) <= 1, "({x},{y}) was {c:?}");
        }
        assert_eq!(c.a(), 255);
    }
    assert_eq!(
        parent
            .image_snapshot()
            .peek_pixels()
            .unwrap()
            .get_color((0, 0)),
        Color::MAGENTA
    );
}
