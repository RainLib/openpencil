//! Actual native host paint on a backed Skia surface. Reuse the opened
//! Pen 2.26 fixture and local source materializer, without I/O or admission changes.

use super::WidgetHostNative;
use crate::backend::{NativeBackend, NativeFrameBackend, NativeFrameResources};
use op_editor_core::{EditorState, PreviewDeviceKind, ThemeMode, Viewport};
use op_editor_ui::{widgets::host_canvas_geometry, Point2D, Rect};
use op_preview_core::presentation_host::PresentationHost;
use skia_safe::{surfaces, Color, Surface};
use std::rc::Rc;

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

const WINDOW: (f32, f32) = (960.0, 660.0);
const DPR: f32 = 2.0;
const EDITOR_CAMERA: Viewport = Viewport {
    pan_x: 270.0,
    pan_y: 150.0,
    zoom: 0.625,
};
// Distinct from the editor camera. Canvas captures halve DPR 2 to 1 at this
// zoom, so the 64 x 44 logical receiver has a 64 x 44 virtual Object extent.
const PLAY_CAMERA: Viewport = Viewport {
    pan_x: 83.25,
    pan_y: 105.5,
    zoom: 0.375,
};
const EARLIER_CUT: [u8; 4] = [255, 50, 191, 255];
const BOARD: [u8; 4] = [16, 21, 35, 255];
const SENTINEL: [u8; 4] = [3, 5, 7, 255];

fn host(require_play_density: bool) -> WidgetHostNative {
    let mut document = op_pen_loader::load_canonical(REFERENCE).unwrap().value;
    op_editor_core::pen_glsl::materialize_project_sources(&mut document, |url| match url {
        "./prepare.glsl" => Some(PREPARE.to_owned()),
        "./read-cut.glsl" if require_play_density => {
            // The opened witness's visible output is unchanged at the
            // correct camera. This counterexample makes both a bare
            // ordered cut and a scope using the editor zoom fail.
            assert!(READ_CUT.contains("src.g > 0.45"));
            Some(READ_CUT.replace(
                "src.g > 0.45",
                concat!(
                "src.g > 0.45 && viewportSize.x == 64.0 && viewportSize.y == 44.0",
                " && textureSize(previousCut, 0).x == 64 && textureSize(previousCut, 0).y == 44"
            ),
            ))
        }
        "./read-cut.glsl" => Some(READ_CUT.to_owned()),
        _ => None,
    });
    let mut state = EditorState::from_document(document);
    state.editor_ui.preserve_authored_geometry = true;
    let mut host = WidgetHostNative::new();
    assert!(host.install_imported_state(state));
    let state = &mut host.editor_state;
    state.editor_ui.home.hide();
    state.editor_ui.workspace.visible = false;
    state.editor_ui.sidebar_open = false;
    state.editor_ui.reduced_motion = true;
    state.editor_ui.theme_mode = ThemeMode::Dark;
    state.viewport = EDITOR_CAMERA;
    host.cache_preview_viewport(WINDOW.0, WINDOW.1);
    host.set_now_ms(1000);
    host
}

fn enter_canvas(host: &mut WidgetHostNative, camera: Viewport) {
    host.set_preview_device(PreviewDeviceKind::Canvas, WINDOW.0, WINDOW.1);
    assert!(host.enter_preview(WINDOW));
    assert!(
        host.preview_active() && !host.device_mode_active() && !host.preview_slideshow_active()
    );
    assert!(!host.play_session().unwrap().is_app_mode());
    host.editor_state.editor_ui.preview.canvas_camera = Some(camera);
    assert_eq!(host.preview_canvas_camera(), camera);
    assert_ne!(host.editor_state.viewport.zoom, camera.zoom);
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

fn draw_window(host: &mut WidgetHostNative, resources: &Rc<NativeFrameResources>) -> Surface {
    let mut surface = raster();
    host.paint(
        &mut NativeFrameBackend::from_surface(resources, &mut surface),
        WINDOW.0,
        WINDOW.1,
    );
    surface
}

fn at(surface: &mut Surface, p: Point2D) -> [u8; 4] {
    let c = surface
        .peek_pixels()
        .unwrap()
        .get_color(((p.x * DPR).floor() as i32, (p.y * DPR).floor() as i32));
    [c.r(), c.g(), c.b(), c.a()]
}

fn scene_point(stage: Rect, camera: Viewport, x: f32, y: f32) -> Point2D {
    stage.origin
        + Point2D::new(
            camera.pan_x + x * camera.zoom,
            camera.pan_y + y * camera.zoom,
        )
}

fn doc_samples(surface: &mut Surface, stage: Rect, camera: Viewport) -> [[u8; 4]; 4] {
    [(90.0, 122.0), (109.0, 122.0), (74.0, 122.0), (108.0, 105.0)]
        .map(|(x, y)| at(surface, scene_point(stage, camera, x, y)))
}

fn near(actual: [u8; 4], expected: [u8; 4]) -> bool {
    actual
        .into_iter()
        .zip(expected)
        .all(|(a, b)| a.abs_diff(b) <= 2)
}

#[test]
fn native_pen_play_canvas_matches_editor_at_the_authored_padded_cut() {
    let mut host = host(false);
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    let mut editor = draw_window(&mut host, &resources);
    let edit_stage = host_canvas_geometry::canvas_rect(&host.editor_state, WINDOW.0, WINDOW.1);
    let edit_camera = host.editor_state.viewport;
    let editor_samples = doc_samples(&mut editor, edit_stage, edit_camera);

    enter_canvas(&mut host, PLAY_CAMERA);
    let stage = host.presentation_shell(WINDOW.0, WINDOW.1).stage;
    let mut play = draw_window(&mut host, &resources);
    assert_eq!(
        host.editor_state.viewport, edit_camera,
        "Play does not rewrite the editor camera"
    );
    let play_samples = doc_samples(&mut play, stage, PLAY_CAMERA);
    for ((edit, play), expected) in
        editor_samples
            .into_iter()
            .zip(play_samples)
            .zip([EARLIER_CUT, EARLIER_CUT, BOARD, BOARD])
    {
        assert!(
            near(edit, expected) && near(play, expected) && near(edit, play),
            "native editor {edit:?}, Canvas Play {play:?}, expected {expected:?}"
        );
    }
    let outside_board = scene_point(stage, PLAY_CAMERA, -12.0, 100.0);
    assert_eq!(
        at(&mut play, outside_board),
        [24, 24, 27, 255],
        "Play's own dark stage behind the scene"
    );
}

#[test]
fn native_pen_play_canvas_keeps_inset_stage_clip_and_uses_the_play_density() {
    let mut host = host(true);
    enter_canvas(&mut host, PLAY_CAMERA);
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    let stage = host.presentation_shell(WINDOW.0, WINDOW.1).stage;
    let mut window = draw_window(&mut host, &resources);
    let padded = doc_samples(&mut window, stage, PLAY_CAMERA)[0];
    assert!(
        near(padded, EARLIER_CUT),
        "actual Play branch uses the scoped Canvas density: {padded:?}"
    );

    // The actual native scene entry also accepts an inset stage. Its left
    // scissor crosses the overflow at x=94, not the receiver's x=100.
    let stage = Rect::xywh(52.0, 43.0, 260.0, 180.0);
    let camera = Viewport {
        pan_x: -35.25,
        pan_y: 24.0,
        ..PLAY_CAMERA
    };
    host.editor_state.editor_ui.preview.canvas_camera = Some(camera);
    let mut surface = raster();
    let clip = surface.canvas().device_clip_bounds();
    let saves = surface.canvas().save_count();
    {
        let mut frame = NativeFrameBackend::from_surface(&resources, &mut surface);
        host.paint_native_play_canvas(&mut frame, stage);
    }
    assert_eq!(surface.canvas().device_clip_bounds(), clip);
    assert_eq!(surface.canvas().save_count(), saves);
    let doc = |x, y| scene_point(stage, camera, x, y);
    assert_eq!(
        at(&mut surface, doc(90.0, 122.0)),
        SENTINEL,
        "stage clips padded output on the left"
    );
    for x in [97.5, 109.0] {
        let ink = at(&mut surface, doc(x, 122.0));
        assert!(
            near(ink, EARLIER_CUT),
            "guarded earlier cut at x={x}: {ink:?}"
        );
    }
    assert_eq!(
        at(&mut surface, doc(108.0, 105.0)),
        BOARD,
        "empty Object alpha keeps authored background"
    );
    assert_eq!(
        at(&mut surface, Point2D::new(85.0, stage.origin.y - 2.0)),
        SENTINEL
    );

    let mut bare = raster();
    {
        let mut backend = resources.backend_mut();
        let mut frame = NativeFrameBackend::new(&mut backend, bare.canvas());
        host.paint_native_play_canvas(&mut frame, stage);
    }
    assert!(
        !near(at(&mut bare, doc(109.0, 122.0)), EARLIER_CUT),
        "the borrowed Canvas fallback must not satisfy the guarded cut"
    );
}
