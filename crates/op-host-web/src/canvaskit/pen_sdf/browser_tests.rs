//! Rust → CanvasKit fixture for the actual shared editor paint entry, with
//! paint-only scene data so the authoring/loader gates stay closed.

use super::*;
use crate::canvaskit::{init_backend, play_canvas::WebPlayCanvasTarget};
use jian_ops_schema::style::PenShaderSource;
use js_sys::Uint8Array;
use op_editor_ui::layout_scene::{NodeKind, SceneFillLayer, SceneNode};
use op_editor_ui::widgets::{canvas_viewport_paint::paint_node, PaintCx};
use op_editor_ui::{Color, ImageBlendMode, Point2D, Rect};
use op_pen_loader::payload::{PenShaderStage, ShaderPayload};
use op_preview_core::canvas_stage::PlayCanvasSceneTarget;
use wasm_bindgen_test::wasm_bindgen_test;
use web_sys::HtmlCanvasElement;

const WIDTH: u32 = 164;
const HEIGHT: u32 = 140;
const MIXED: &str = r"
/** @content */ uniform sampler2D previous;
/** @sdf */ uniform sampler2D field;
/** @resolution */ uniform vec2 view;
void main() {
    vec2 uv = gl_FragCoord.xy / view;
    float r = texture2D(field, uv).r > 2.0 ? 1.0 : 0.0;
    gl_FragColor = vec4(r, 0.0, texture2D(previous, uv).b * 0.5, 1.0);
}
";
const ANALYTIC: &str = r"
/** @sdf */ uniform sampler2D field;
void main() {
    float r = texture2D(field, vec2(0.5)).r;
    gl_FragColor = r > 4.0 ? vec4(0,1,0,1) : vec4(1,0,0,1);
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

fn shader(glsl: &str, bounds: Rect) -> SceneFillLayer {
    let payload = ShaderPayload::from_pen_shader(
        &PenShaderSource {
            url: "fixture.glsl".into(),
            glsl: Some(glsl.into()),
        },
        None,
        PenShaderStage::Fill,
    )
    .expect("explicit in-memory fixture projection");
    SceneFillLayer::Shader {
        shader: payload.to_scene(1.0, [bounds.size.x, bounds.size.y]),
        blend_mode: ImageBlendMode::Normal,
    }
}

fn path() -> SceneNode {
    let mut node = SceneNode::leaf("sdf-path", NodeKind::Path);
    node.bounds = Rect::xywh(12.0, 10.0, 64.25, 48.5);
    node.svg_path = Some("M0 0 H64.25 V48.5 H0 Z M18 12 H44 V33 H18 Z".into());
    node.path_closed = true;
    node.even_odd_fill = true;
    node.opacity = 0.5;
    node.uses_shader_textures = true;
    node.fill_layers = vec![
        shader(MIXED, node.bounds),
        SceneFillLayer::Solid {
            color: Color::BLUE,
            blend_mode: ImageBlendMode::Normal,
        },
    ];
    node
}

fn paint_fixture(backend: &mut dyn RenderBackend, path: &SceneNode, analytic: &SceneNode) {
    let mut cx = PaintCx { backend };
    let cull = Rect::xywh(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    paint_node(&mut cx, path, Point2D::new(4.0, 4.0), 1.5, cull);
    paint_node(&mut cx, analytic, Point2D::ZERO, 1.0, cull);
}

fn pixel(frame: &[u8], dpr: u32, x: u32, y: u32) -> &[u8] {
    let start = ((y * dpr * WIDTH * dpr + x * dpr) * 4) as usize;
    &frame[start..start + 4]
}

#[wasm_bindgen_test(async)]
async fn pen_generated_fill_editor_painter_on_canvas_kit() {
    let script = concat!(
        include_str!("../../../assets/canvaskit/canvaskit.js"),
        "\nglobalThis.CanvasKitInit = CanvasKitInit;"
    );
    js_sys::eval(script).unwrap();
    install_frame_clock(include_bytes!("../../../assets/canvaskit/canvaskit.wasm"));
    let _clock = FrameClock;
    let document = web_sys::window().unwrap().document().unwrap();
    let path = path();
    let mut analytic = SceneNode::leaf("sdf-rect", NodeKind::Rect);
    analytic.bounds = Rect::xywh(112.0, 95.0, 34.0, 29.0);
    analytic.fill_layers = vec![shader(ANALYTIC, analytic.bounds)];

    for dpr in [1, 2] {
        let id = format!("pen-sdf-editor-painter-{dpr}");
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
            !backend.ck.pen_fill_target().unwrap().is_null(),
            "GPU target required"
        );

        backend.begin_frame();
        backend.ck.clear(0.0, 0.0, 0.0, 1.0);
        paint_fixture(&mut backend, &path, &analytic);
        backend.end_frame();
        let plain = frame_rgba(&id, width, height).to_vec();
        let previous = pixel(&plain, dpr, 38, 59);
        assert_eq!(&previous[..2], [0, 0]);
        assert!((127..=128).contains(&previous[2]));
        assert_eq!(previous[3], 255);
        assert_eq!(pixel(&plain, dpr, 125, 107), [0, 0, 0, 255]);

        backend.begin_frame();
        backend.ck.clear(0.0, 0.0, 0.0, 1.0);
        backend.paint_mounted_editor(|root| {
            paint_editor_canvas_with_pen(root, 1.5, |active| {
                paint_fixture(active, &path, &analytic)
            })
        });
        backend.end_frame();
        let active = frame_rgba(&id, width, height).to_vec();
        let mixed = pixel(&active, dpr, 38, 59);
        assert!(
            (126..=129).contains(&mixed[0]) && (62..=65).contains(&mixed[2]),
            "{mixed:?}"
        );
        assert_eq!(pixel(&active, dpr, 68, 44), [0, 0, 0, 255], "even-odd hole");
        assert_eq!(
            pixel(&active, dpr, 125, 107),
            [0, 255, 0, 255],
            "analytic root"
        );

        // The full Play host has a separate authored-file fixture. Use the
        // same scene target for this paint-only generated Fill, with admission closed.
        backend.begin_frame();
        backend.ck.clear(0.0, 0.0, 0.0, 1.0);
        backend.paint_mounted_editor(|root| {
            let mut stage = WebPlayCanvasTarget(root);
            let clip = Rect::xywh(0.0, 0.0, 151.0, HEIGHT as f32);
            stage.backend_mut().save();
            stage.backend_mut().clip_rect(clip);
            stage.paint_scene_content(0.75, &mut |active| {
                let mut cx = PaintCx { backend: active };
                paint_node(&mut cx, &analytic, Point2D::new(50.0, 40.0), 0.75, clip);
            });
            stage.backend_mut().restore();
        });
        backend.end_frame();
        let play = frame_rgba(&id, width, height).to_vec();
        assert_eq!(pixel(&play, dpr, 144, 125), [0, 255, 0, 255]);
        assert_eq!(pixel(&play, dpr, 155, 125), [0, 0, 0, 255]);
        canvas.remove();
    }
}
