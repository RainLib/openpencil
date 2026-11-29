//! Actual mounted Web frame paint on a vendored CanvasKit WebGL surface.

use super::WidgetHost;
use crate::bundled_library::Mode;
use crate::canvaskit::{init_backend, play_canvas::paint_mounted_host, CanvasKitBackend};
use js_sys::Uint8Array;
use op_editor_core::{EditorState, PenDocument, PreviewDeviceKind, ThemeMode, Viewport};
use op_editor_ui::{Color, Rect, RenderBackend};
use op_preview_core::presentation_host::PresentationHost;
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_test::wasm_bindgen_test;
use web_sys::HtmlCanvasElement;

mod routed_fade_tests;

const REFERENCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/testing/pen-effect-web/authored-cut/reference.pen"
));
const PREPARE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/testing/pen-effect-web/authored-cut/prepare.glsl"
));
const READ_CUT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/testing/pen-effect-web/authored-cut/read-cut.glsl"
));
const SURFACE: (u32, u32) = (640, 420);
const FULL: (f32, f32) = (SURFACE.0 as f32, SURFACE.1 as f32);
const CLIPPED: (f32, f32) = (610.0, 390.0);
const MOUNT_MS: u64 = 1_000;
const MODE: Mode = Mode::Standard {
    offer_library: true,
};
const EDIT_CAMERA: Viewport = Viewport {
    pan_x: 45.0,
    pan_y: 80.0,
    zoom: 0.625,
};
const PLAY_CAMERA: Viewport = Viewport {
    pan_x: 114.25,
    pan_y: 105.5,
    zoom: 0.375,
};
const CLIP_CAMERA: Viewport = Viewport {
    // The right edge clips the receiver at document x=110, through the ink.
    pan_x: CLIPPED.0 - 110.0 * PLAY_CAMERA.zoom,
    ..PLAY_CAMERA
};
const PINK: [u8; 4] = [255, 51, 191, 255];
const BOARD: [u8; 4] = [16, 21, 35, 255];

#[wasm_bindgen(module = "/tests/motion-parity.js")]
extern "C" {
    #[wasm_bindgen(js_name = installFrameClock)]
    fn install_frame_clock(wasm: &[u8]);
    #[wasm_bindgen(js_name = restoreFrameClock)]
    fn restore_frame_clock();
    #[wasm_bindgen(js_name = frameIsGpu)]
    fn frame_is_gpu(id: &str) -> bool;
    #[wasm_bindgen(js_name = frameRgba)]
    fn frame_rgba(id: &str, width: u32, height: u32) -> Uint8Array;
}

struct FrameClock;

impl FrameClock {
    fn install() -> Self {
        js_sys::eval(concat!(
            include_str!("../../assets/canvaskit/canvaskit.js"),
            "\nglobalThis.CanvasKitInit = CanvasKitInit;"
        ))
        .unwrap();
        install_frame_clock(include_bytes!("../../assets/canvaskit/canvaskit.wasm"));
        Self
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        restore_frame_clock();
    }
}

async fn gpu_surface(id: &str, dpr: u32) -> (HtmlCanvasElement, CanvasKitBackend) {
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: HtmlCanvasElement = document
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_id(id);
    canvas.set_width(SURFACE.0 * dpr);
    canvas.set_height(SURFACE.1 * dpr);
    document.body().unwrap().append_child(&canvas).unwrap();
    let backend = init_backend(id, dpr as f32, SURFACE.0, SURFACE.1)
        .await
        .unwrap();
    assert!(frame_is_gpu(id), "not a WebGL-backed CanvasKit surface");
    (canvas, backend)
}

fn configured_host(
    document: PenDocument,
    backend: &CanvasKitBackend,
    reduced_motion: bool,
) -> WidgetHost {
    let mut host = WidgetHost::new();
    host.editor_state = EditorState::from_document(document);
    host.editor_state.editor_ui.home.hide();
    host.editor_state.editor_ui.workspace.visible = false;
    host.editor_state.editor_ui.sidebar_open = false;
    host.editor_state.editor_ui.reduced_motion = reduced_motion;
    host.editor_state.editor_ui.theme_mode = ThemeMode::Dark;
    host.editor_state.viewport = EDIT_CAMERA;
    host.set_op_ck(backend.op_ck());
    host.set_now_ms(MOUNT_MS);
    host
}

fn enter_canvas(host: &mut WidgetHost, backend: &CanvasKitBackend) {
    host.set_preview_device(PreviewDeviceKind::Canvas, FULL.0, FULL.1);
    assert!(host.enter_preview_from_browser(FULL.0, FULL.1, Some(backend.op_ck())));
    assert!(host.is_preview_active() && host.is_ordinary_play_canvas());
    host.editor_state.editor_ui.preview.canvas_camera = Some(PLAY_CAMERA);
}

fn host(dpr: u32, backend: &CanvasKitBackend) -> WidgetHost {
    let mut document = op_pen_loader::load_canonical(REFERENCE).unwrap().value;
    let guard = "src.g > 0.45";
    assert_eq!(READ_CUT.matches(guard).count(), 1);
    let density_guard = format!(
        "{guard} && viewportSize.x == 64.0 && viewportSize.y == 44.0 \
        && textureSize(previousCut, 0).x == {} && textureSize(previousCut, 0).y == {}",
        32 * dpr,
        22 * dpr
    );
    op_editor_core::pen_glsl::materialize_project_sources(&mut document, |url| match url {
        "./prepare.glsl" => Some(PREPARE.to_owned()),
        "./read-cut.glsl" => Some(READ_CUT.replace(guard, &density_guard)),
        _ => None,
    });
    let mut host = configured_host(document, backend, true);
    enter_canvas(&mut host, backend);
    assert!(!host.play_session().unwrap().is_app_mode());
    host
}

struct Frame {
    rgba: Vec<u8>,
    dpr: u32,
}

fn near(actual: [u8; 4], expected: [u8; 4]) -> bool {
    actual
        .into_iter()
        .zip(expected)
        .all(|(a, b)| a.abs_diff(b) <= 2)
}

fn stage_point(camera: Viewport, (x, y): (f32, f32)) -> (f32, f32) {
    (
        camera.pan_x + x * camera.zoom,
        camera.pan_y + y * camera.zoom,
    )
}

impl Frame {
    fn capture(id: &str, dpr: u32) -> Self {
        let (w, h) = (SURFACE.0 * dpr, SURFACE.1 * dpr);
        let rgba = frame_rgba(id, w, h).to_vec();
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        Self { rgba, dpr }
    }

    fn pixel(&self, (x, y): (f32, f32)) -> [u8; 4] {
        let x = (x * self.dpr as f32).floor() as u32;
        let y = (y * self.dpr as f32).floor() as u32;
        assert!(x < SURFACE.0 * self.dpr && y < SURFACE.1 * self.dpr);
        let start = ((y * SURFACE.0 * self.dpr + x) * 4) as usize;
        self.rgba[start..start + 4].try_into().unwrap()
    }

    fn expect(&self, point: (f32, f32), expected: [u8; 4], why: &str) {
        let actual = self.pixel(point);
        assert!(
            near(actual, expected),
            "DPR {} {point:?} {why}: {actual:?}, expected {expected:?}",
            self.dpr,
        );
    }

    fn doc(&self, camera: Viewport, point: (f32, f32), expected: [u8; 4], why: &str) {
        self.expect(stage_point(camera, point), expected, why);
    }
}

fn begin_frame(backend: &mut CanvasKitBackend) {
    backend.begin_frame();
    // The strip outside the requested stage is an opaque untouched control.
    backend.fill_rect(Rect::xywh(0.0, 0.0, FULL.0, FULL.1), Color::BLACK);
}

#[wasm_bindgen_test(async)]
async fn pen_play_canvas_shader_cuts_on_canvas_kit() {
    let _clock = FrameClock::install();
    for dpr in [1, 2] {
        let id = format!("pen-play-canvas-{dpr}");
        let (canvas, mut backend) = gpu_surface(&id, dpr).await;
        let mut host = host(dpr, &backend);

        begin_frame(&mut backend);
        paint_mounted_host(&mut backend, &mut host, MODE, FULL.0, FULL.1);
        backend.end_frame();
        let full = Frame::capture(&id, dpr);
        for probe in [(90.0, 122.0), (109.0, 122.0), (114.0, 122.0)] {
            full.doc(PLAY_CAMERA, probe, PINK, "must read the earlier green cut");
        }
        for probe in [(74.0, 122.0), (108.0, 105.0)] {
            full.doc(PLAY_CAMERA, probe, BOARD, "empty Object must retain board");
        }

        host.editor_state.editor_ui.preview.canvas_camera = Some(CLIP_CAMERA);
        begin_frame(&mut backend);
        paint_mounted_host(&mut backend, &mut host, MODE, CLIPPED.0, CLIPPED.1);
        backend.fill_rect(Rect::xywh(CLIPPED.0 + 10.0, 10.0, 6.0, 6.0), Color::WHITE);
        backend.end_frame();
        let clipped = Frame::capture(&id, dpr);
        clipped.doc(CLIP_CAMERA, (90.0, 122.0), PINK, "visible padded output");
        clipped.doc(CLIP_CAMERA, (106.0, 122.0), PINK, "inside the stage clip");
        clipped.doc(CLIP_CAMERA, (114.0, 122.0), [0, 0, 0, 255], "clipped ink");
        clipped.expect((CLIPPED.0 + 12.0, 12.0), [255; 4], "clip restored");

        begin_frame(&mut backend);
        host.paint_dyn(&mut backend, CLIPPED.0, CLIPPED.1);
        backend.end_frame();
        let bare = Frame::capture(&id, dpr);
        let ink = bare.pixel(stage_point(CLIP_CAMERA, (106.0, 122.0)));
        assert!(
            ink[3] == 255 && !near(ink, PINK) && !near(ink, BOARD),
            "DPR {dpr} bare Play retains ink without satisfying the scoped color: {ink:?}"
        );
        bare.doc(
            CLIP_CAMERA,
            (108.0, 105.0),
            BOARD,
            "bare Play retains board",
        );
        assert_eq!(host.editor_state.viewport, EDIT_CAMERA);
        assert_eq!(host.preview_canvas_camera(), CLIP_CAMERA);
        canvas.remove();
    }
}
