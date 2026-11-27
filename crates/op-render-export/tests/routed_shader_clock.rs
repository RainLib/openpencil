#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use std::io::{Cursor, Read};

use jian_ops_schema::node::PenNode;
use op_editor_core::motion_export::{
    MotionExportBackground, MotionExportFormat, MotionExportRequest, MotionExportTrigger,
};
use op_editor_core::{EditorState, NodeId};
use op_editor_ui::layout_scene::LayoutScene;
use op_editor_ui::widgets::canvas_paint_scene::canvas_paint_scene;
use op_editor_ui::widgets::{CanvasViewport, PaintCx, Widget};
use op_editor_ui::{Point2D, Rect};
use op_host_native::{NativeBackend, NativeFrameBackend};
use op_preview_core::PreviewSession;
use op_render_export::{export_editor_state, EditorExportScope};
use skia_safe::{surfaces, AlphaType, ColorType, ImageInfo, Surface};

const DOC: &str =
    include_str!("../../op-preview-core/tests/fixtures/motion/routed_shader_clock.op");
const SVG: &str =
    include_str!("../../op-preview-core/tests/fixtures/motion/routed_shader_clock.svg");
const SIZE: (i32, i32) = (320, 480);
const FPS: u32 = 25;
const VIEWPORT: Rect = Rect::xywh(0.0, 0.0, 320.0, 480.0);
const ROUTE_AT: u64 = 100_000;

fn rgba(surface: &mut Surface) -> Vec<u8> {
    let info = ImageInfo::new(SIZE, ColorType::RGBA8888, AlphaType::Unpremul, None);
    let stride = SIZE.0 as usize * 4;
    let mut pixels = vec![0; stride * SIZE.1 as usize];
    assert!(surface.read_pixels(&info, &mut pixels, stride, (0, 0)));
    pixels
}

fn pixel(frame: &[u8], x: usize, y: usize) -> &[u8] {
    let start = (y * SIZE.0 as usize + x) * 4;
    &frame[start..start + 4]
}

fn render_timeline(editor: &EditorState, base: &LayoutScene, now_ms: u64) -> Vec<u8> {
    let sampled = canvas_paint_scene(editor, base, None, now_ms);
    let mut canvas = CanvasViewport::from_editor(editor, sampled.as_ref().unwrap_or(base));
    canvas.now_ms = now_ms;
    let mut backend = NativeBackend::with_dpi(1.0);
    let mut surface = surfaces::raster_n32_premul(SIZE).unwrap();
    canvas.paint(
        &mut PaintCx {
            backend: &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        },
        VIEWPORT,
    );
    rgba(&mut surface)
}

fn render_mount_layer(play: &mut PreviewSession, t_ms: u64) -> Vec<u8> {
    let now_ms = ROUTE_AT + t_ms;
    play.set_now_ms(now_ms);
    let mut backend = NativeBackend::with_dpi(1.0);
    let mut surface = surfaces::raster_n32_premul(SIZE).unwrap();
    // Compare only the mounted B layer, not the intentional A/B composite.
    play.paint_framed(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        "screen-b",
        VIEWPORT,
        Point2D::ZERO,
        1.0,
        None,
        None,
        now_ms,
    );
    rgba(&mut surface)
}

fn export_sequence(editor: &EditorState) -> zip::ZipArchive<Cursor<Vec<u8>>> {
    let artifact = export_editor_state(
        editor,
        &EditorExportScope::Motion(MotionExportRequest {
            root_id: "screen-b".into(),
            format: MotionExportFormat::PngSequence,
            trigger: MotionExportTrigger::Mount,
            fps: FPS,
            scale: 1.0,
            duration_ms: Some(800),
            repeat: false,
            background: MotionExportBackground::White,
            reduced_motion: None,
        }),
    )
    .unwrap();
    zip::ZipArchive::new(Cursor::new(artifact.bytes)).unwrap()
}

fn export_frame(archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>, sample_ms: u64) -> Vec<u8> {
    let index = sample_ms * u64::from(FPS) / 1000;
    let mut png = Vec::new();
    archive
        .by_name(&format!("frame-{index:04}.png"))
        .unwrap()
        .read_to_end(&mut png)
        .unwrap();
    let mut png = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
    let mut rgba = vec![0; png.output_buffer_size().unwrap()];
    let info = png.next_frame(&mut rgba).unwrap();
    assert_eq!((info.width as i32, info.height as i32), SIZE);
    match info.color_type {
        png::ColorType::Rgba => rgba,
        png::ColorType::Rgb => rgba
            .chunks_exact(3)
            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
            .collect(),
        other => panic!("unexpected PNG color type {other:?}"),
    }
}

fn assert_pixels(reference: &[u8], actual: &[u8], sample_ms: u64, surface: &str) {
    assert_eq!(reference.len(), actual.len());
    assert_eq!(
        reference
            .chunks_exact(4)
            .zip(actual.chunks_exact(4))
            .enumerate()
            .find(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| (i % SIZE.0 as usize, i / SIZE.0 as usize, a, b)),
        None,
        "{surface} differs from the timeline at {sample_ms} ms",
    );
}

#[test]
fn paused_seek_play_layer_and_png_export_share_the_masked_shader_and_svg_pixels() {
    let doc = jian_ops_schema::load_str(DOC).unwrap().value;
    let authored = serde_json::to_vec(&doc).unwrap();

    let mut play = PreviewSession::enter(
        &doc,
        (320.0, 480.0),
        &Default::default(),
        0,
        false,
        false,
        op_pen_loader::layout_measure_backend(),
        ROUTE_AT - 800,
    )
    .unwrap();
    play.begin_lifecycle(ROUTE_AT - 800);
    play.set_now_ms(ROUTE_AT);
    assert!(play.dispatch_tap(160.0, 432.0));
    assert!(play.reconcile(ROUTE_AT).switched);
    assert_eq!(play.framed_root().unwrap().0, "screen-b");

    let mut editor = EditorState::from_document(doc);
    editor.ui.active_page_index = 1;
    editor.viewport.pan_x = 0.0;
    editor.viewport.pan_y = 0.0;
    editor.viewport.zoom = 1.0;
    editor.toggle_motion_timeline();
    assert_eq!(editor.motion_timeline_projection().clip_ms, 800.0);
    let base = op_pen_loader::editor_state_to_active_page_layout_scene(&editor);
    let mut export = export_sequence(&editor);
    assert_eq!(export.len(), 21);

    editor.toggle_motion_playback(10_000);
    assert!(editor.tick_motion_timeline(10_400));
    let mid = render_timeline(&editor, &base, 10_400);
    editor.toggle_motion_playback(10_400);
    assert!(!editor.tick_motion_timeline(40_000));
    assert_pixels(&mid, &render_timeline(&editor, &base, 40_000), 400, "pause");

    let mut frames = Vec::new();
    for (head, sample) in [
        (0.0, 0),
        (199.6, 200),
        (400.0, 400),
        (600.0, 600),
        (800.0, 800),
    ] {
        editor.scrub_motion_playhead(head, 40_000);
        let timeline = render_timeline(&editor, &base, 40_000);
        assert_pixels(
            &timeline,
            &render_mount_layer(&mut play, sample),
            sample,
            "Play",
        );
        assert_pixels(
            &timeline,
            &export_frame(&mut export, sample),
            sample,
            "PNG export",
        );
        frames.push(timeline);
    }
    assert_pixels(&mid, &frames[2], 400, "paused playback versus seek");
    // Independent probes rule out equality caused by a missing shader,
    // missing vector, disabled mask, or an empty text layer.
    for frame in &frames {
        assert_eq!(
            pixel(frame, 32, 124),
            [250, 246, 239, 255],
            "outside alpha mask"
        );
    }
    assert_ne!(
        pixel(&frames[1], 160, 269),
        pixel(&frames[3], 160, 269),
        "shader phase"
    );
    assert_eq!(
        pixel(&frames[1], 84, 223),
        [23, 50, 79, 255],
        "moving SVG path"
    );
    assert_ne!(pixel(&frames[3], 84, 223), [23, 50, 79, 255]);
    assert!((163..189).any(|y| (84..197).any(|x| pixel(&mid, x, y) == [23, 50, 79, 255])));
    assert_eq!(serde_json::to_vec(&editor.doc).unwrap(), authored);
}

#[test]
fn fixture_path_is_the_editable_result_of_svg_import() {
    let mut imported = EditorState::new();
    assert_eq!(imported.import_svg(&mut 1, SVG, (0.0, 0.0)), 1);
    let Some(PenNode::Group(group)) = imported.active_children().last() else {
        panic!("the importer must create an editable group");
    };
    let Some([PenNode::Path(source)]) = group.children.as_deref() else {
        panic!("SVG must import as a path, not an image");
    };
    let mut state = EditorState::from_document(jian_ops_schema::load_str(DOC).unwrap().value);
    for (page, id) in ["a-vector", "b-vector"].into_iter().enumerate() {
        state.ui.active_page_index = page;
        let Some(PenNode::Path(fixture)) =
            op_editor_core::walkers::find_node(state.active_children(), &NodeId::new(id))
        else {
            panic!("fixture must keep its editable path");
        };
        assert_eq!(fixture.d, source.d);
        assert_eq!(fixture.width, source.width);
        assert_eq!(fixture.height, source.height);
        assert_eq!(fixture.closed, source.closed);
    }
}
