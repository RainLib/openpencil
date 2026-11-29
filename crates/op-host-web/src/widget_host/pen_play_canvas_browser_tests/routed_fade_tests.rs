//! Deterministic WebGL paint of the authored route shared with native R257.

use super::{
    begin_frame, configured_host, enter_canvas, gpu_surface, near, stage_point, Frame, FrameClock,
    WidgetHost, CLIPPED, EDIT_CAMERA, FULL, MODE, MOUNT_MS, PLAY_CAMERA,
};
use crate::canvaskit::{play_canvas::paint_mounted_host, CanvasKitBackend};
use jian_ops_schema::motion::MotionPreference;
use op_editor_core::{scene_template_catalog::TemplateScene, PenDocument, PreviewDeviceKind};
use op_editor_ui::{Color, Rect, RenderBackend};
use op_preview_core::presentation_host::PresentationHost;
use wasm_bindgen_test::wasm_bindgen_test;

macro_rules! fixture {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/testing/r257-native-pen-routed-fade/",
            $file
        ))
    };
}

const ID: &str = "pen-play-routed-fade";
const DPR: u32 = 2;
const START_MS: u64 = MOUNT_MS + 400;
const MID_MS: u64 = START_MS + 400;
const END_MS: u64 = START_MS + 800;
const A_BOARD: [u8; 4] = [16, 21, 35, 255];
const B_BOARD: [u8; 4] = [32, 40, 64, 255];
const A_INK: [u8; 4] = [255, 0, 255, 255];
const B_INK: [u8; 4] = [0, 255, 255, 255];
const B_LOWER: [u8; 4] = [255, 128, 0, 255];
const STAGE: [u8; 4] = [24, 24, 27, 255];

fn route() -> PenDocument {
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
    document
}

fn fade_pixel(outgoing: [u8; 4], entering: [u8; 4], progress: f32) -> [u8; 4] {
    // Two source-over draws against the stage, rather than direct interpolation.
    let a = 1.0 - progress;
    std::array::from_fn(|i| {
        (f32::from(outgoing[i]) * a * a
            + f32::from(entering[i]) * progress
            + f32::from(STAGE[i]) * a * progress)
            .round() as u8
    })
}

fn capture_play_frame(
    backend: &mut CanvasKitBackend,
    host: &mut WidgetHost,
    (w, h): (f32, f32),
    mounted: bool,
) -> Frame {
    begin_frame(backend);
    if mounted {
        paint_mounted_host(backend, host, MODE, w, h);
    } else {
        host.paint_dyn(backend, w, h);
    }
    backend.fill_rect(Rect::xywh(w + 10.0, 10.0, 6.0, 6.0), Color::WHITE);
    backend.end_frame();
    Frame::capture(ID, DPR)
}

#[wasm_bindgen_test(async)]
async fn mounted_play_canvas_binds_pen_per_routed_fade_scene() {
    let _clock = FrameClock::install();
    let (canvas, mut backend) = gpu_surface(ID, DPR).await;
    let mut host = configured_host(route(), &backend, false);
    enter_canvas(&mut host, &backend);
    let play = host.play_session_mut().unwrap();
    assert!(play.is_app_mode());
    play.set_motion_preference(MotionPreference::Full);

    let before = capture_play_frame(&mut backend, &mut host, FULL, true);
    before.doc(PLAY_CAMERA, (29.0, 92.0), A_INK, "A at mount");
    host.set_now_ms(START_MS);
    let button = stage_point(PLAY_CAMERA, (263.0, 187.0));
    assert!(host.apply_press(button.0, button.1, FULL.0, FULL.1));
    assert!(host.apply_release_with_viewport(FULL.0, FULL.1));

    let start = capture_play_frame(&mut backend, &mut host, FULL, true);
    let play = host.play_session().unwrap();
    assert_eq!(play.framed_root().unwrap().0, "screen-b");
    assert!(play.transition_active());
    let camera = host.preview_canvas_camera();
    assert_ne!(
        camera, PLAY_CAMERA,
        "route recenters before either layer paints"
    );
    assert_eq!(camera.zoom, PLAY_CAMERA.zoom);
    start.doc(camera, (6.0, 92.0), A_INK, "outgoing cut at tap");
    start.doc(camera, (29.0, 92.0), A_BOARD, "A moved before the tap");
    start.doc(camera, (139.0, 88.0), A_BOARD, "B starts transparent");

    // At a quarter of the Fade, A's frozen time is 0.4 s and B's is 0.2 s.
    // These points distinguish the clocks even if a swap is invisible at half.
    host.set_now_ms(START_MS + 200);
    let early = capture_play_frame(&mut backend, &mut host, FULL, true);
    early.doc(
        camera,
        (26.0, 92.0),
        fade_pixel(A_BOARD, B_INK, 0.25),
        "outgoing A must not sample B's earlier time",
    );
    early.doc(
        camera,
        (38.0, 92.0),
        fade_pixel(A_BOARD, B_BOARD, 0.25),
        "entering B must not sample A's later time",
    );

    host.set_now_ms(MID_MS);
    let mid = capture_play_frame(&mut backend, &mut host, FULL, true);
    assert!(host.play_session().unwrap().transition_active());
    let half_fade = |a, b| fade_pixel(a, b, 0.5);
    let overlap = half_fade(A_INK, B_INK);
    let boards = half_fade(A_BOARD, B_BOARD);
    for x in [6.0, 21.0] {
        mid.doc(camera, (x, 92.0), overlap, "frozen A and advancing B");
    }
    mid.doc(
        camera,
        (36.0, 92.0),
        half_fade(A_BOARD, B_INK),
        "only B moved right",
    );
    mid.doc(camera, (44.0, 92.0), boards, "B has not reached x=44 yet");
    mid.doc(camera, (21.0, 74.0), boards, "empty Object alpha");
    mid.doc(camera, (-4.0, 92.0), STAGE, "authored ancestor clip");
    mid.doc(
        camera,
        (139.0, 88.0),
        half_fade(A_BOARD, B_LOWER),
        "B's own lower scene",
    );

    let bare = capture_play_frame(&mut backend, &mut host, FULL, false);
    assert!(!near(bare.pixel(stage_point(camera, (6.0, 92.0))), overlap));
    bare.doc(
        camera,
        (21.0, 74.0),
        boards,
        "unmounted target keeps vector composition",
    );

    // The stage's right edge is at authored x=22. A's cut reads x=25
    // to draw x=17, even though x=25 lies outside the destination clip.
    let clipped_camera = op_editor_core::Viewport {
        pan_x: CLIPPED.0 - 22.0 * camera.zoom,
        ..camera
    };
    host.editor_state.editor_ui.preview.canvas_camera = Some(clipped_camera);
    let inset = capture_play_frame(&mut backend, &mut host, CLIPPED, true);
    inset.doc(
        clipped_camera,
        (17.0, 92.0),
        overlap,
        "whole detached Object capture",
    );
    inset.doc(
        clipped_camera,
        (27.0, 92.0),
        [0, 0, 0, 255],
        "stage scissor",
    );
    inset.expect((CLIPPED.0 + 12.0, 12.0), [255; 4], "stage clip restored");

    for kind in [PreviewDeviceKind::Phone, PreviewDeviceKind::Desktop] {
        host.set_preview_device(kind, CLIPPED.0, CLIPPED.1);
        assert!(host.device_mode_active() && !host.is_ordinary_play_canvas());
        let frame = host.preview_device_frame.as_ref().unwrap();
        assert!(
            (0.25..0.5).contains(&frame.fit),
            "fixture must remain eligible at this fit"
        );
        let point = (
            frame.content_origin.x + 6.0 * frame.fit,
            frame.content_origin.y + 92.0 * frame.fit,
        );
        let device = capture_play_frame(&mut backend, &mut host, CLIPPED, true);
        assert!(host.play_session().unwrap().transition_active());
        let unmounted = capture_play_frame(&mut backend, &mut host, CLIPPED, false);
        assert_eq!(
            device.pixel(point),
            unmounted.pixel(point),
            "{kind:?} stays bare"
        );
        assert!(
            device.pixel(point)[2] < 100,
            "{kind:?} unexpectedly rendered the Object cuts"
        );
    }

    host.set_preview_device(PreviewDeviceKind::Canvas, FULL.0, FULL.1);
    host.editor_state.editor_ui.preview.canvas_camera = Some(camera);
    host.set_now_ms(END_MS);
    let end = capture_play_frame(&mut backend, &mut host, FULL, true);
    assert!(!host.play_session().unwrap().transition_active());
    end.doc(camera, (6.0, 92.0), B_BOARD, "no outgoing ink");
    end.doc(camera, (44.0, 92.0), B_INK, "B's settled cut keeps moving");
    end.doc(camera, (139.0, 88.0), B_LOWER, "B's settled lower scene");
    assert_eq!(host.editor_state.viewport, EDIT_CAMERA);
    assert_eq!(host.preview_canvas_camera(), camera);

    let mut deck = configured_host(route(), &backend, true);
    let viewport = (160.0, 220.0);
    deck.editor_state.editor_ui.scenario = Some(TemplateScene::Slides);
    assert!(deck.enter_preview_from_browser(viewport.0, viewport.1, Some(backend.op_ck())));
    assert!(deck.preview_slideshow_active() && !deck.is_ordinary_play_canvas());
    let (pose, _) = deck.slideshow_camera(viewport.0, viewport.1).unwrap();
    assert!((0.25..0.5).contains(&pose.zoom));
    let presented = capture_play_frame(&mut backend, &mut deck, viewport, true);
    let unmounted = capture_play_frame(&mut backend, &mut deck, viewport, false);
    let point = stage_point(pose, (6.0, 92.0));
    assert_eq!(
        presented.pixel(point),
        unmounted.pixel(point),
        "deck stays bare"
    );
    assert!(!near(presented.pixel(point), A_INK));
    presented.doc(pose, (21.0, 74.0), A_BOARD, "deck retains the board");
    canvas.remove();
}
