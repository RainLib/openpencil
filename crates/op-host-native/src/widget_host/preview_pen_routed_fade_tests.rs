//! Drive the real native Play window paint and routed pointer path at
//! deterministic frame times, without a window, daemon, or personal profile.

use super::WidgetHostNative;
use crate::backend::{NativeBackend, NativeFrameBackend, NativeFrameResources};
use op_editor_core::{EditorState, PreviewDeviceKind, ThemeMode, Viewport};
use op_editor_ui::{Point2D, Rect};
use op_preview_core::presentation_host::PresentationHost;
use skia_safe::{surfaces, Color, Surface};
use std::rc::Rc;

macro_rules! fixture {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/testing/r257-native-pen-routed-fade/",
            $file
        ))
    };
}

const WINDOW: (f32, f32) = (960.0, 660.0);
const DPR: f32 = 2.0;
const MOUNT: u64 = 10_000;
const START: u64 = MOUNT + 400;
const MID: u64 = START + 400;
const END: u64 = START + 800;
const ENTRY_CAMERA: Viewport = Viewport {
    pan_x: 290.25,
    pan_y: 250.5,
    zoom: 0.375,
};
const EDITOR_ZOOM: f32 = 0.625;
type Pixel = [u8; 4];
const A_BOARD: Pixel = [16, 21, 35, 255];
const B_BOARD: Pixel = [32, 40, 64, 255];
const A_INK: Pixel = [255, 0, 255, 255];
const B_INK: Pixel = [0, 255, 255, 255];
const B_BACKDROP: Pixel = [255, 128, 0, 255];
const STAGE: Pixel = [24, 24, 27, 255];
const SENTINEL: Pixel = [3, 5, 7, 255];

fn play() -> WidgetHostNative {
    let mut document = op_pen_loader::load_canonical(fixture!("route.pen"))
        .unwrap()
        .value;
    op_editor_core::pen_glsl::materialize_project_sources(&mut document, |url| {
        Some(
            match url {
                "./prepare.glsl" => fixture!("prepare.glsl"),
                "./moving-a.glsl" => fixture!("moving-a.glsl"),
                "./moving-b.glsl" => fixture!("moving-b.glsl"),
                "./backdrop-b.glsl" => fixture!("backdrop-b.glsl"),
                _ => panic!("unexpected shader URL {url}"),
            }
            .to_owned(),
        )
    });
    let mut state = EditorState::from_document(document);
    state.editor_ui.preserve_authored_geometry = true;
    let mut host = WidgetHostNative::new();
    assert!(host.install_imported_state(state));
    let state = &mut host.editor_state;
    state.editor_ui.home.hide();
    state.editor_ui.workspace.visible = false;
    state.editor_ui.sidebar_open = false;
    state.editor_ui.reduced_motion = false;
    state.editor_ui.theme_mode = ThemeMode::Dark;
    state.viewport.zoom = EDITOR_ZOOM;
    host.cache_preview_viewport(WINDOW.0, WINDOW.1);
    host.set_preview_device(PreviewDeviceKind::Canvas, WINDOW.0, WINDOW.1);
    host.set_now_ms(MOUNT);
    assert!(host.enter_preview(WINDOW));
    assert!(
        host.preview_active() && !host.device_mode_active() && !host.preview_slideshow_active()
    );
    let play = host.play_session().unwrap();
    assert!(play.is_app_mode());
    assert_eq!(play.current_path_for_test(), "/");
    host.editor_state.editor_ui.preview.canvas_camera = Some(ENTRY_CAMERA);
    host
}

fn raster() -> Surface {
    let mut surface =
        surfaces::raster_n32_premul(((WINDOW.0 * DPR) as i32, (WINDOW.1 * DPR) as i32)).unwrap();
    surface
        .canvas()
        .clear(Color::from_argb(255, SENTINEL[0], SENTINEL[1], SENTINEL[2]));
    surface.canvas().scale((DPR, DPR));
    surface
}

fn window(host: &mut WidgetHostNative, resources: &Rc<NativeFrameResources>) -> Surface {
    let mut surface = raster();
    let saves = surface.canvas().save_count();
    let clip = surface.canvas().device_clip_bounds();
    host.paint(
        &mut NativeFrameBackend::from_surface(resources, &mut surface),
        WINDOW.0,
        WINDOW.1,
    );
    assert_eq!(surface.canvas().save_count(), saves);
    assert_eq!(surface.canvas().device_clip_bounds(), clip);
    surface
}

fn point(stage: Rect, camera: Viewport, x: f32, y: f32) -> Point2D {
    stage.origin
        + Point2D::new(
            camera.pan_x + x * camera.zoom,
            camera.pan_y + y * camera.zoom,
        )
}

fn pixel(surface: &mut Surface, at: Point2D) -> Pixel {
    let c = surface
        .peek_pixels()
        .unwrap()
        .get_color(((at.x * DPR).floor() as i32, (at.y * DPR).floor() as i32));
    [c.r(), c.g(), c.b(), c.a()]
}

fn near(a: Pixel, b: Pixel) -> bool {
    a.into_iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3)
}

fn check(surface: &mut Surface, at: Point2D, expected: Pixel, why: &str) {
    let actual = pixel(surface, at);
    assert!(
        near(actual, expected),
        "{why}: {actual:?}, expected {expected:?} at {at:?}"
    );
}

fn half_fade(outgoing: Pixel, entering: Pixel, background: Pixel) -> Pixel {
    // Existing Canvas Fade source-overs two half-alpha opaque boards onto
    // the stage. This is intentionally not a direct A/B interpolation.
    std::array::from_fn(|i| {
        let sum = u16::from(outgoing[i]) + 2 * u16::from(entering[i]) + u16::from(background[i]);
        ((sum + 2) / 4) as u8
    })
}

#[test]
fn native_pen_routed_fade_composites_moving_cuts_at_start_mid_and_end() {
    let mut host = play();
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    let stage = host.presentation_shell(WINDOW.0, WINDOW.1).stage;
    let mut before = window(&mut host, &resources);
    assert_eq!(host.preview_canvas_camera(), ENTRY_CAMERA);
    check(
        &mut before,
        point(stage, ENTRY_CAMERA, 29.0, 92.0),
        A_INK,
        "before: A at mount",
    );
    host.set_now_ms(START);
    let board = host
        .play_session()
        .unwrap()
        .current_screen_scene_rect()
        .unwrap();
    // Inside the authored button, clear of its nested label.
    let press = point(
        stage,
        ENTRY_CAMERA,
        board.origin.x + 264.0,
        board.origin.y + 187.0,
    );
    assert!(host.apply_press_at(press.x, press.y, WINDOW.0, WINDOW.1, START));
    assert!(host.apply_release_with_viewport_at(WINDOW.0, WINDOW.1, START));

    // A real host frame reconciles the pointer's navigation and recenters
    // before either layer paints. Both use the new pan and the Play zoom.
    let mut start = window(&mut host, &resources);
    let play = host.play_session().unwrap();
    assert_eq!(play.current_path_for_test(), "/b");
    assert!(play.transition_active());
    let camera = host.preview_canvas_camera();
    assert_ne!(camera, ENTRY_CAMERA);
    assert_eq!(camera.zoom, ENTRY_CAMERA.zoom);
    assert_eq!(host.editor_state.viewport.zoom, EDITOR_ZOOM);
    let doc = |x, y| point(stage, camera, x, y);
    let blend = |a, b| half_fade(a, b, STAGE);
    check(
        &mut start,
        doc(6.0, 92.0),
        A_INK,
        "start: A overflows the receiver",
    );
    check(&mut start, doc(21.0, 92.0), A_INK, "start: A retained cut");
    check(
        &mut start,
        doc(29.0, 92.0),
        A_BOARD,
        "A had already moved before the tap",
    );
    for x in [36.0, 44.0] {
        check(&mut start, doc(x, 92.0), A_BOARD, "start: A's board");
    }
    check(
        &mut start,
        doc(-4.0, 92.0),
        STAGE,
        "A's screen clip hides the left ink",
    );
    check(
        &mut start,
        doc(21.0, 74.0),
        A_BOARD,
        "start: empty Object alpha",
    );
    check(
        &mut start,
        doc(139.0, 88.0),
        A_BOARD,
        "B is invisible at zero",
    );

    host.set_now_ms(MID);
    let mut mid = window(&mut host, &resources);
    assert!(host.play_session().unwrap().transition_active());
    for x in [6.0, 21.0] {
        check(
            &mut mid,
            doc(x, 92.0),
            blend(A_INK, B_INK),
            "mid: A holds, B moves",
        );
    }
    check(
        &mut mid,
        doc(-4.0, 92.0),
        STAGE,
        "mid: authored screen clip stays put",
    );
    check(
        &mut mid,
        doc(36.0, 92.0),
        blend(A_BOARD, B_INK),
        "B has moved into x=36",
    );
    check(
        &mut mid,
        doc(44.0, 92.0),
        blend(A_BOARD, B_BOARD),
        "B hasn't reached x=44",
    );
    check(
        &mut mid,
        doc(21.0, 74.0),
        blend(A_BOARD, B_BOARD),
        "empty Object alpha",
    );
    check(
        &mut mid,
        doc(139.0, 88.0),
        blend(A_BOARD, B_BACKDROP),
        "B samples its own lower scene",
    );

    // The same production scene entry accepts an inset stage. Its left clip
    // is at authored x=15. At x=21, B reads x=13 of its prior cut, before
    // the visible stage. The final draw clips, but the Object input must not.
    let inset = Rect::xywh(52.0, 43.0, 260.0, 180.0);
    let inset_camera = Viewport {
        pan_x: -15.0 * camera.zoom,
        pan_y: 24.0,
        ..camera
    };
    host.editor_state.editor_ui.preview.canvas_camera = Some(inset_camera);
    let mut clipped = raster();
    let saves = clipped.canvas().save_count();
    let clip = clipped.canvas().device_clip_bounds();
    {
        let mut frame = NativeFrameBackend::from_surface(&resources, &mut clipped);
        host.paint_native_play_canvas(&mut frame, inset);
    }
    assert_eq!(clipped.canvas().save_count(), saves);
    assert_eq!(clipped.canvas().device_clip_bounds(), clip);
    host.editor_state.editor_ui.preview.canvas_camera = Some(camera);
    let inset_doc = |x, y| point(inset, inset_camera, x, y);
    check(
        &mut clipped,
        inset_doc(11.0, 92.0),
        SENTINEL,
        "outside the inset stage clip",
    );
    check(
        &mut clipped,
        inset_doc(21.0, 92.0),
        half_fade(A_INK, B_INK, SENTINEL),
        "inset uses the whole detached earlier cut",
    );

    // A borrowed bare Canvas still paints its vector stage and route, but
    // must not satisfy the two guarded earlier-cut samples.
    let mut bare = raster();
    {
        let mut backend = resources.backend_mut();
        let mut frame = NativeFrameBackend::new(&mut backend, bare.canvas());
        host.paint(&mut frame, WINDOW.0, WINDOW.1);
    }
    assert!(!near(pixel(&mut bare, doc(6.0, 92.0)), blend(A_INK, B_INK)));
    assert!(!near(
        pixel(&mut bare, doc(21.0, 92.0)),
        blend(A_INK, B_INK)
    ));
    check(
        &mut bare,
        doc(21.0, 74.0),
        blend(A_BOARD, B_BOARD),
        "bare keeps vector boards",
    );
    check(&mut bare, doc(-4.0, 92.0), STAGE, "bare keeps the clip");

    host.set_now_ms(END);
    let mut end = window(&mut host, &resources);
    assert!(!host.play_session().unwrap().transition_active());
    assert_eq!(host.preview_canvas_camera(), camera);
    check(&mut end, doc(6.0, 92.0), B_BOARD, "end: no outgoing ink");
    for x in [21.0, 36.0, 44.0] {
        check(
            &mut end,
            doc(x, 92.0),
            B_INK,
            "end: B's settled cut keeps moving",
        );
    }
    check(
        &mut end,
        doc(-4.0, 92.0),
        STAGE,
        "end: screen clip stays put",
    );
    check(
        &mut end,
        doc(21.0, 74.0),
        B_BOARD,
        "end: empty Object alpha",
    );
    check(
        &mut end,
        doc(139.0, 88.0),
        B_BACKDROP,
        "end: B's own lower scene",
    );
}
