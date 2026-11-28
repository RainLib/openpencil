//! Native diagnostic for the real motion renderer. No readback or raw-frame
//! injection is exposed to a shipped host or socket.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use jian_core::motion::{Clip, ClipTrigger};
use op_editor_core::{walkers::find_node, EditorState, NodeId};
use serde_json::json;
use skia_safe::{surfaces, AlphaType, Color, ColorSpace, ColorType, ImageInfo, Surface};

#[path = "mp4_clip_probe_tests.rs"]
mod clip_probe;
#[path = "mp4_shadow_tests.rs"]
mod mp4_shadow;
#[cfg(feature = "raster-trace")]
#[path = "raster_tail_tests.rs"]
mod raster_tail;

use super::{read_surface_rgba, FrameRenderer};
use op_motion_export::FrameClock;

#[test]
#[ignore = "writes every native raster and encoder input to OP_MP4_ATTRIBUTION_DIR"]
fn capture_native_mp4_frame_inputs() {
    let dir = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    fs::create_dir_all(&dir).unwrap();
    let document =
        jian_ops_schema::load_str(include_str!("../../tests/fixtures/pen-dev-mask-export.op"))
            .unwrap()
            .value;
    let state = EditorState::from_document(document);
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
    let root = find_node(state.active_children(), &NodeId::new("effect-board")).unwrap();
    let clip = Clip::build(root, &ClipTrigger::Mount);
    let clock = FrameClock::new(12, clip.duration_ms()).unwrap();
    let renderer = FrameRenderer::new(&scene, "effect-board", 1.0, clip)
        .unwrap()
        .with_options(false, false);
    let (width, height) = renderer.size();
    let times: Vec<_> = (0..clock.frame_count()).map(|i| clock.time_at(i)).collect();
    assert_eq!((width, height, times.len()), (384, 240, 13));
    let len = width as usize * height as usize * 4;
    let mut raster = BufWriter::new(File::create(dir.join("native-raster.rgba")).unwrap());
    let mut readback = BufWriter::new(File::create(dir.join("native-readback.rgba")).unwrap());
    let mut srgb = BufWriter::new(File::create(dir.join("native-explicit-srgb.rgba")).unwrap());
    let srgb_info = ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Premul,
        ColorSpace::new_srgb(),
    );
    let (mut raw, mut rgba) = (vec![0; len], vec![0; len]);
    let mut format = None;
    for &time in &times {
        let mut surface = renderer.render(time).unwrap();
        let observed = copy_opaque_raster(&mut surface, &mut raw);
        assert_eq!(*format.get_or_insert(observed), observed);
        read_surface_rgba(&mut surface, &mut rgba).unwrap();
        assert_eq!(raw, rgba, "native surface to readback at {time} ms");
        raster.write_all(&raw).unwrap();
        readback.write_all(&rgba).unwrap();
        // Keep geometry and paint unchanged, but match CanvasKit's explicit
        // sRGB allocation. This arm is not a replacement for the daemon MP4.
        let mut candidate = surfaces::raster(&srgb_info, None, None).unwrap();
        let canvas = candidate.canvas();
        canvas.clear(Color::WHITE);
        canvas.scale((renderer.scene.scale, renderer.scene.scale));
        let origin = renderer.scene.bounds.origin;
        canvas.translate((-origin.x, -origin.y));
        renderer.paint_sample(canvas, time);
        copy_opaque_raster(&mut candidate, &mut raw);
        srgb.write_all(&raw).unwrap();
    }
    raster.flush().unwrap();
    readback.flush().unwrap();
    srgb.flush().unwrap();
    let (color, row_bytes) = format.unwrap();
    let metadata = json!({
        "width": width, "height": height, "fps": 12, "scale": 1,
        "trigger": "mount", "root": "effect-board", "sampleTimesMs": times,
        "rasterColorType": format!("{color:?}"), "rasterRowBytes": row_bytes,
        "tracePixelFormat": "opaque RGBA (only channel order normalized)",
    });
    println!("native trace: {metadata}");
    fs::write(
        dir.join("native-readback.json"),
        serde_json::to_vec_pretty(&metadata).unwrap(),
    )
    .unwrap();
}

fn copy_opaque_raster(surface: &mut Surface, rgba: &mut [u8]) -> (ColorType, usize) {
    let width = surface.width() as usize;
    let height = surface.height() as usize;
    let pixmap = surface.peek_pixels().expect("native raster surface");
    let color = pixmap.color_type();
    let row_bytes = pixmap.row_bytes();
    let bytes = pixmap.bytes().unwrap();
    assert!(matches!(color, ColorType::RGBA8888 | ColorType::BGRA8888));
    assert_eq!(pixmap.alpha_type(), skia_safe::AlphaType::Premul);
    for y in 0..height {
        let row = &bytes[y * row_bytes..y * row_bytes + width * 4];
        for (source, dest) in row
            .chunks_exact(4)
            .zip(rgba[y * width * 4..][..width * 4].chunks_exact_mut(4))
        {
            // The surface is opaque, so this proves readback using only a
            // channel swizzle, not Skia's conversion or a PNG round trip.
            assert_eq!(source[3], 255);
            dest.copy_from_slice(source);
            if color == ColorType::BGRA8888 {
                dest.swap(0, 2);
            }
        }
    }
    (color, row_bytes)
}
