//! Real shared editor paint through the mounted CanvasKit capability.
//! Fixtures use explicit paint projection, never normal authoring admission.

use super::*;
use crate::canvaskit::init_backend;
use jian_ops_schema::style::PenShaderSource;
use js_sys::Uint8Array;
use op_editor_ui::layout_scene::{NodeKind, SceneEffectStage, SceneNode};
use op_editor_ui::render_backend::{TextureComposite, TextureLayer};
use op_editor_ui::widgets::{canvas_viewport_paint::paint_node, PaintCx};
use op_editor_ui::{Color, ImageBlendMode, Point2D, Rect};
use op_pen_loader::payload::{PenShaderStage, ShaderPayload};
use wasm_bindgen_test::wasm_bindgen_test;
use web_sys::HtmlCanvasElement;

const WIDTH: u32 = 254;
const HEIGHT: u32 = 196;
const ZOOM: f32 = 1.25;

const COPY: &str = r"
/** @resolution */ uniform vec2 view;
/** @content */ uniform sampler2D ink;
void main() {
    vec4 src = texture2D(ink, gl_FragCoord.xy / view);
    if (view.x != 64.0 || textureSize(ink, 0).x != EXPECTED_EXTENT) {
        gl_FragColor = vec4(1.0, 0.0, 1.0, 1.0);
    } else {
        gl_FragColor = vec4(0.0, 1.0, 0.0, src.a);
    }
}
";
const PRIOR: &str = r"
/** @content */ uniform sampler2D ink;
/** @resolution */ uniform vec2 view;
void main() {
    float a = texture2D(ink, gl_FragCoord.xy / view).a;
    gl_FragColor = vec4(0.25, 0.0, 0.75, a * 0.8);
}
";
const SDF: &str = r"
/** @sdf */ uniform sampler2D field;
/** @content */ uniform sampler2D prior;
/** @resolution */ uniform vec2 view;
void main() {
    vec2 uv = gl_FragCoord.xy / view;
    float a = texture2D(prior, uv).a;
    float d = texture2D(field, uv).r;
    gl_FragColor = vec4(d > 0.5 ? 1.0 : 0.0, 0.0, a, 1.0);
}
";

#[wasm_bindgen(module = "/tests/motion-parity.js")]
extern "C" {
    #[wasm_bindgen(js_name = installFrameClock)]
    fn install_frame_clock(wasm: &[u8]);
    #[wasm_bindgen(js_name = restoreFrameClock)]
    fn restore_frame_clock();
    #[wasm_bindgen(js_name = frameRgba)]
    fn frame_rgba(id: &str, width: u32, height: u32) -> Uint8Array;
}

struct FrameClock;

impl Drop for FrameClock {
    fn drop(&mut self) {
        restore_frame_clock();
    }
}

fn effect(source: &str, bounds: Rect, opacity: f32) -> SceneEffectStage {
    let payload = ShaderPayload::from_pen_shader(
        &PenShaderSource {
            url: "fixture.glsl".into(),
            glsl: Some(source.into()),
        },
        None,
        PenShaderStage::Effect,
    )
    .expect("explicit scene projection");
    SceneEffectStage::PenShader(payload.to_scene(opacity, bounds.size.to_array()))
}

fn ink(id: &str, bounds: Rect, color: Color) -> SceneNode {
    let mut n = SceneNode::leaf(id, NodeKind::Rect);
    n.bounds = bounds;
    n.fill = Some(color);
    n
}

fn receiver(id: &str, bounds: Rect, children: Vec<SceneNode>) -> SceneNode {
    let mut n = SceneNode::leaf(id, NodeKind::Frame);
    n.bounds = bounds;
    n.uses_shader_textures = true;
    n.composite_opacity = 0.5;
    n.children = children;
    n
}

fn fixtures(dpr: u32) -> (SceneNode, SceneNode) {
    let mut object = receiver(
        "object-receiver",
        Rect::xywh(14.0, 101.0, 64.0, 44.0),
        vec![ink(
            "padded-object",
            Rect::xywh(7.0, 110.0, 32.0, 27.0),
            Color::GREEN.with_alpha(0.8),
        )],
    );
    object.effect_stack = vec![effect(
        &COPY.replace("EXPECTED_EXTENT", &(64 * dpr).to_string()),
        object.bounds,
        0.75,
    )];
    let mut nested = receiver(
        "nested-receiver",
        Rect::xywh(111.0, 36.0, 64.0, 48.0),
        vec![
            ink(
                "opaque-child",
                Rect::xywh(101.0, 45.0, 38.0, 30.0),
                Color::BLUE,
            ),
            ink(
                "quarter-alpha",
                Rect::xywh(155.0, 45.0, 16.0, 30.0),
                Color::BLUE.with_alpha(0.25),
            ),
        ],
    );
    nested.rotation = std::f32::consts::FRAC_PI_2;
    nested.effect_stack = vec![
        effect(PRIOR, nested.bounds, 1.0),
        effect(SDF, nested.bounds, 0.75),
    ];
    (object, nested)
}

fn draw_nodes(active: &mut dyn RenderBackend, object: &SceneNode, nested: &SceneNode) {
    let cull = Rect::xywh(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    paint_node(
        &mut PaintCx { backend: active },
        object,
        Point2D::ZERO,
        ZOOM,
        cull,
    );
    let layer = TextureLayer {
        bounds: Some(Rect::xywh(124.0, 18.0, 108.0, 120.0)),
        backdrop: false,
        composite: TextureComposite::Color {
            opacity: 0.8,
            mode: ImageBlendMode::Normal,
        },
    };
    let mut paint = |child: &mut dyn RenderBackend| {
        child.save();
        child.clip_rect(Rect::xywh(140.0, 32.0, 90.0, 84.0));
        paint_node(
            &mut PaintCx { backend: child },
            nested,
            Point2D::ZERO,
            ZOOM,
            cull,
        );
        child.restore();
    };
    assert!(
        active.with_texture_layer(layer, &mut paint),
        "compatible child layer"
    );
}

fn sample(frame: &[u8], dpr: u32, x: u32, y: u32) -> &[u8] {
    let start = ((y * dpr * WIDTH * dpr + x * dpr) * 4) as usize;
    &frame[start..start + 4]
}

fn near(actual: &[u8], expected: [u8; 4]) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(&a, b)| a.abs_diff(b) <= 3),
        "{actual:?} was not near {expected:?}"
    );
}

#[wasm_bindgen_test(async)]
async fn pen_effect_editor_painter_on_canvas_kit() {
    let script = concat!(
        include_str!("../../../assets/canvaskit/canvaskit.js"),
        "\nglobalThis.CanvasKitInit = CanvasKitInit;"
    );
    js_sys::eval(script).unwrap();
    install_frame_clock(include_bytes!("../../../assets/canvaskit/canvaskit.wasm"));
    let _clock = FrameClock;
    let document = web_sys::window().unwrap().document().unwrap();

    for dpr in [1, 2] {
        let id = format!("pen-effect-editor-{dpr}");
        let (width, height) = (WIDTH * dpr, HEIGHT * dpr);
        let canvas: HtmlCanvasElement = document
            .create_element("canvas")
            .unwrap()
            .dyn_into()
            .unwrap();
        canvas.set_id(&id);
        canvas.set_width(width);
        canvas.set_height(height);
        document.body().unwrap().append_child(&canvas).unwrap();
        let mut backend = init_backend(&id, dpr as f32, WIDTH, HEIGHT).await.unwrap();
        assert!(
            !backend.ck.pen_effect_target().unwrap().is_null(),
            "GPU target required"
        );
        let (object, nested) = fixtures(dpr);
        backend.begin_frame();
        backend.ck.clear(0.0, 0.0, 0.0, 1.0);
        backend.paint_mounted_editor(|root| {
            crate::canvaskit::paint_editor_canvas_with_pen(root, ZOOM, |active| {
                draw_nodes(active, &object, &nested)
            });
        });
        backend.end_frame();
        let frame = frame_rgba(&id, width, height).to_vec();
        // Root Object samples the picture outside the logical frame and
        // receives its independent shader and receiving-root opacity.
        near(sample(&frame, dpr, 12, 151), [0, 77, 0, 255]);
        assert_eq!(sample(&frame, dpr, 6, 151), [0, 0, 0, 255]);
        // Pivot = authored frame center (143,60), then 1.25x camera.
        // Blue encodes alpha of the earlier cut, not source RGB or final opacity.
        near(sample(&frame, dpr, 179, 48), [77, 0, 61, 255]);
        near(sample(&frame, dpr, 179, 99), [0, 0, 15, 255]);
        assert_eq!(
            sample(&frame, dpr, 179, 30),
            [0, 0, 0, 255],
            "ancestor clip"
        );
        assert_eq!(
            sample(&frame, dpr, 142, 60),
            [0, 0, 0, 255],
            "not an unrotated field"
        );
        canvas.remove();
    }
}
