//! R51 scratch exporter. The same ignored test is linked normally and with
//! two experimental Skia objects. No runtime dispatch switch is set.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::time::Instant;

use jian_core::motion::{Clip, ClipTrigger};
use op_editor_core::{
    motion_export::{
        MotionExportBackground, MotionExportFormat, MotionExportRequest, MotionExportTrigger,
    },
    walkers::find_node,
    EditorState, NodeId,
};
use op_motion_export::{FrameClock, Mp4Encoder};
use serde_json::json;

use super::FrameRenderer;
use crate::{export_editor_state, EditorExportScope};

#[test]
#[ignore = "measured whole-clip native export to OP_R51_EXPORT_DIR"]
fn capture_r51_native_shadow() {
    let dir = PathBuf::from(std::env::var_os("OP_R51_EXPORT_DIR").unwrap());
    fs::create_dir_all(&dir).unwrap();
    let source = include_str!("../../tests/fixtures/pen-dev-mask-export.op");
    let document = jian_ops_schema::load_str(source).unwrap().value;
    let editor = EditorState::from_document(document);
    let scope = EditorExportScope::Motion(MotionExportRequest {
        root_id: "effect-board".into(),
        format: MotionExportFormat::Mp4,
        trigger: MotionExportTrigger::Mount,
        fps: 12,
        scale: 1.0,
        duration_ms: None,
        repeat: true,
        background: MotionExportBackground::White,
        reduced_motion: None,
    });
    let export = || export_editor_state(&editor, &scope).unwrap().bytes;
    let bytes = export(); // Unmeasured warmup. This is the native File export path.
    let mut export_ns = Vec::new();
    for _ in 0..7 {
        let start = Instant::now();
        let sample = export();
        export_ns.push(start.elapsed().as_nanos() as u64);
        assert_eq!(sample, bytes, "repeat product export");
    }
    fs::write(dir.join("native.mp4"), &bytes).unwrap();

    // The timed paint/read and push below are the same calls as the product
    // loop. Capture independently, then prove it made the same MP4 bytes.
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&editor);
    let root = find_node(editor.active_children(), &NodeId::new("effect-board")).unwrap();
    let clip = Clip::build(root, &ClipTrigger::Mount);
    let clock = FrameClock::new(12, clip.duration_ms()).unwrap();
    let renderer = FrameRenderer::new(&scene, "effect-board", 1.0, clip)
        .unwrap()
        .with_options(false, false);
    let size = renderer.size();
    assert_eq!((size, clock.frame_count()), ((384, 240), 13));
    let mut pixels = vec![0; size.0 as usize * size.1 as usize * 4];
    let mut captured = Vec::with_capacity(pixels.len() * clock.frame_count() as usize);
    let mut buffer = Cursor::new(Vec::new());
    let mut encoder = Mp4Encoder::new(&mut buffer, size, clock).unwrap();
    let mut frames = Vec::new();
    for index in 0..clock.frame_count() {
        let at_ms = clock.time_at(index);
        let start = Instant::now();
        renderer.read_rgba(at_ms, &mut pixels).unwrap();
        let paint_read_ns = start.elapsed().as_nanos() as u64;
        let start = Instant::now();
        encoder.push_rgba(&pixels).unwrap();
        let encode_push_ns = start.elapsed().as_nanos() as u64;
        assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
        captured.extend_from_slice(&pixels);
        frames.push(json!({
            "frame": index, "timeMs": at_ms,
            "paintReadNs": paint_read_ns, "encodePushNs": encode_push_ns,
        }));
    }
    encoder.finish().unwrap();
    assert_eq!(
        buffer.into_inner(),
        bytes,
        "captured RGBA re-encodes the File export"
    );

    fs::write(dir.join("native-readback.rgba"), captured).unwrap();
    let report = json!({
        "size": size, "fixture": "pen-dev-mask-export.op", "scope": "effect-board",
        "exportPath": "export_editor_state/Motion", "reencodedBytesEqual": true,
        "warmExportNs": export_ns, "frames": frames,
    });
    fs::write(
        dir.join("timings.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
}
