//! Frame-zero evidence from the real native MP4 renderer and the shared scene.

use super::*;
use std::path::Path;

#[cfg(all(
    feature = "raster-build-control",
    target_os = "macos",
    target_arch = "aarch64"
))]
#[path = "raster_build_control_tests.rs"]
mod build_control;

fn capture_frame(dir: &Path, raw: &str) {
    let document = jian_ops_schema::load_str(raw).unwrap().value;
    let state = EditorState::from_document(document);
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
    let root = find_node(state.active_children(), &NodeId::new("effect-board")).unwrap();
    let clip = Clip::build(root, &ClipTrigger::Mount);
    let renderer = FrameRenderer::new(&scene, "effect-board", 1.0, clip)
        .unwrap()
        .with_options(false, false);
    assert_eq!(renderer.size(), (384, 240));
    let mut surface = op_host_native::raster_trace::capture(dir, || renderer.render(0).unwrap());
    let mut rgba = vec![0; 384 * 240 * 4];
    copy_opaque_raster(&mut surface, &mut rgba);
    fs::write(dir.join("frame0.rgba"), rgba).unwrap();
}

#[test]
#[ignore = "explicit raster-only frame-zero evidence"]
fn capture_raster_tail_stages() {
    let dir = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    capture_frame(
        &dir.join("native-stages"),
        include_str!("../../tests/fixtures/pen-dev-mask-export.op"),
    );
}

#[test]
#[ignore = "compares equal-input CPU restores without the project renderer"]
fn capture_raster_tail_restore_replays() {
    let dir = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    replay_restores(&dir, &dir.join("restore-native"));
}

fn replay_restores(dir: &Path, dest: &Path) {
    use skia_safe::{images, BlendMode, ClipOp, Data, Matrix, Paint, RRect, Rect as SkRect};

    let text = fs::read_to_string(dir.join("restore-inputs.json")).unwrap();
    let cases: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    fs::create_dir_all(dest).unwrap();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let pair = |key| {
            let [x, y] = serde_json::from_value::<[i32; 2]>(case[key].clone()).unwrap();
            (x, y)
        };
        let matrix = |key| {
            let [a, b, c, d, e, f, g, h, i] =
                serde_json::from_value::<[f32; 9]>(case[key].clone()).unwrap();
            Matrix::new_all(a, b, c, d, e, f, g, h, i)
        };
        let (w, h) = pair("parentSize");
        let (sw, sh) = pair("childSize");
        let info = |w, h| {
            ImageInfo::new(
                (w, h),
                ColorType::RGBA8888,
                AlphaType::Premul,
                ColorSpace::new_srgb(),
            )
        };
        let parent = fs::read(dir.join(case["parentFile"].as_str().unwrap())).unwrap();
        let child = fs::read(dir.join(case["childFile"].as_str().unwrap())).unwrap();
        let white = vec![255; 4 * sw as usize * sh as usize];
        let transparent = vec![0; 4 * w as usize * h as usize];
        let [l, t, r, b] = serde_json::from_value::<[f32; 4]>(case["clip"].clone()).unwrap();
        let radius = case["radius"].as_f64().unwrap() as f32;
        let rrect = RRect::new_rect_xy(SkRect::new(l, t, r, b), radius, radius);
        let offset = pair("offset");
        for mode in ["aa", "hard", "none", "coverage", "aa-web-ctm"] {
            if case["modes"]
                .as_array()
                .is_some_and(|modes| !modes.iter().any(|v| v == mode))
            {
                continue;
            }
            let (src, dst) = if mode == "coverage" {
                (&white, &transparent)
            } else {
                (&child, &parent)
            };
            let image =
                images::raster_from_data(&info(sw, sh), Data::new_copy(src), sw as usize * 4)
                    .unwrap();
            let mut readback = vec![0_u8; src.len()];
            assert!(image.read_pixels(
                &info(sw, sh),
                &mut readback,
                sw as usize * 4,
                (0, 0),
                skia_safe::image::CachingHint::Disallow,
            ));
            assert_eq!(&readback, src);
            let mut memory = dst.clone();
            let mut surface =
                surfaces::wrap_pixels(&info(w, h), &mut memory, w as usize * 4, None).unwrap();
            assert_eq!(surface.peek_pixels().unwrap().bytes().unwrap(), dst);
            let canvas = surface.canvas();
            canvas.concat(&matrix("parentCtm").into());
            if mode != "none" {
                canvas.clip_rrect(rrect, ClipOp::Intersect, mode != "hard");
            }
            canvas.reset_matrix();
            if mode == "aa-web-ctm" {
                canvas.concat(&matrix("webDeviceCtm").into());
            }
            let mut paint = Paint::default();
            let blend = if mode != "coverage" && case["blend"] == "destination-in" {
                BlendMode::DstIn
            } else {
                BlendMode::SrcOver
            };
            paint.set_alpha_f(1.0).set_blend_mode(blend);
            canvas.draw_image(image, (offset.0 as f32, offset.1 as f32), Some(&paint));
            let pixels = surface.peek_pixels().unwrap();
            fs::write(
                dest.join(format!("{name}-{mode}.rgba")),
                pixels.bytes().unwrap(),
            )
            .unwrap();
        }
    }
}
