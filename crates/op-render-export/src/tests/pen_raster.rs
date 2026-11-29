//! Official still-raster entries, using synthetic projected author data.
//! The earlier cut paints only into scratch, not the output image.

use super::{decode_rgba, pixel_at};
use crate::test_support::{filled_rect, scene_with};
use crate::{
    export_node_raster_with_margin, export_raster, node_bounds, page_bounds, paint_nodes,
    render_file_page_png, render_page_raster_bytes, render_page_rgba, render_raster_bytes,
    RasterFormat,
};
use base64::Engine as _;
use jian_ops_schema::style::ShaderTexture;
use op_editor_ui::{
    layout_scene::{
        stable_image_source_id, Effect, GeneratedShaderInput, LayoutScene, NodeKind,
        SceneEffectStage, SceneFillLayer, SceneGeneratedShaderTexture, SceneNode, SceneShader,
        SceneShaderTexture,
    },
    Color, ImageBlendMode, Rect,
};
use std::{f32::consts::FRAC_PI_2, path::PathBuf};

const SCALE: f32 = 2.0;
const MARGIN: f32 = 6.25;
const CHILD_FILL: &str = r#"// openpencil:pen-texture-extents-v1
uniform shader geometry;
uniform float2 geometry_texelExtent;
half4 main(float2 p) {
    if (geometry_texelExtent.x == 80 && geometry_texelExtent.y == 60
        && geometry.eval(p).r >= 1.0) return half4(1, 1, 0, 1);
    if (geometry_texelExtent.x != 160 || geometry_texelExtent.y != 120
        || geometry.eval(p).r < 1.0) return half4(1, 0, 1, 1);
    return half4(0, 1, 0, 1);
}
"#;
const FIRST: &str = r#"// openpencil:pen-texture-extents-v1
uniform shader base;
uniform shader lower;
uniform float2 size;
uniform float2 base_texelExtent;
uniform float2 lower_texelExtent;
half4 main(float2 p) {
    if (size.x != 64 || size.y != 48 || base_texelExtent.x != 128 || base_texelExtent.y != 96
        || lower_texelExtent.x != 128 || lower_texelExtent.y != 96) return half4(1, 0, 1, 1);
    // The live ancestor clip removes this part of the rotated child. It
    // still has the generated Fill, local opacity and subpixel AA in Object.
    half4 c = base.eval(float2(-4.5, 0.5));
    half edge = base.eval(float2(6.25, -3)).a;
    if (c.g < 0.70 || c.a > 0.79 || c.r > 0.02 || edge < 0.12 || edge > 0.64
        || base.eval(float2(-5, 25)).a > 0.02 || base.eval(float2(-15, 0)).a > 0.02
        || base.eval(float2(15, 20)).r < 0.95) return half4(1, 0, 1, 1);
    // The +90-degree receiver turns the horizontal page color step into
    // a vertical line in fragment coordinates. This is sharp, not blurred.
    half4 left = lower.eval(float2(31, 25));
    half4 right = lower.eval(float2(52, 25));
    if (left.r < 0.97 || left.b > 0.02 || right.b < 0.97
        || lower.eval(float2(-15, 25)).r < 0.97) return half4(1, 0, 1, 1);
    if (p.x < 5 || p.x > 44 || p.y < 8 || p.y > 37) return half4(0);
    return half4(0, 0, 1, 1);
}
"#;
const OUTER: &str = r#"// openpencil:pen-texture-extents-v1
uniform shader previous;
uniform shader sdf_field;
uniform shader paper;
uniform float2 previous_texelExtent;
uniform float2 sdf_field_texelExtent;
uniform float2 paper_texelExtent;
half4 main(float2 p) {
    if (previous_texelExtent.x != 128 || previous_texelExtent.y != 96
        || sdf_field_texelExtent.x != 128 || sdf_field_texelExtent.y != 96
        || paper_texelExtent.x != 5 || paper_texelExtent.y != 3) return half4(1, 0, 1, 1);
    if (previous.eval(float2(24, 22)).b < 0.97 || previous.eval(float2(-6, 36)).a > 0.02
        || sdf_field.eval(float2(24, 22)).r < 5.0 || sdf_field.eval(float2(-6, 36)).r > -3.0
        || paper.eval(float2(7.5, -1.5)).g < 0.97) return half4(1, 0, 1, 1);
    if (p.y >= 27 && p.y <= 41) return half4(0);
    return half4(0, 1, 0, 1);
}
"#;

fn shader(sksl: &str, opacity: f32) -> SceneShader {
    SceneShader {
        sksl: sksl.into(),
        sample_time: None,
        uniforms: vec![],
        textures: vec![],
        generated_textures: vec![],
        opacity,
        fallback: Color::rgb_u8(255, 0, 255),
    }
}

fn texture(name: &str, input: ShaderTexture) -> SceneShaderTexture {
    let image_id = match &input {
        ShaderTexture::Image { url } => stable_image_source_id(url),
        _ => 0,
    };
    SceneShaderTexture {
        name: name.into(),
        input,
        image_id,
    }
}

fn generated(
    name: &str,
    position: usize,
    input: GeneratedShaderInput,
) -> SceneGeneratedShaderTexture {
    SceneGeneratedShaderTexture {
        name: name.into(),
        position,
        input,
    }
}

fn paper() -> String {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 5, 3);
    encoder.set_color(png::ColorType::Rgba);
    let mut pixels = [255, 0, 0, 255].repeat(15);
    pixels[28..32].copy_from_slice(&[0, 255, 0, 255]); // texel (2, 1)
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn child_fill() -> SceneNode {
    let mut child = SceneNode::leaf("overflow-path", NodeKind::Path);
    child.bounds = Rect::xywh(13.0, 17.0, 80.0, 60.0);
    child.svg_path = Some("M0 0 H17.25 V18 H0 Z M45 24 H80 V60 H45 Z".into());
    child.composite_opacity = 0.75;
    child.uses_shader_textures = true;
    let mut fill = shader(CHILD_FILL, 1.0);
    fill.generated_textures = vec![generated("geometry", 0, GeneratedShaderInput::GeometrySdf)];
    // Real loader projection keeps the historical primary paint as well
    // as the canonical stack. Bounds collection uses that compatibility
    // fill to recognize painted SVG paths.
    child.fill = Some(fill.fallback);
    child.shader = Some(fill.clone());
    child.fill_layers = vec![SceneFillLayer::Shader {
        shader: fill,
        blend_mode: ImageBlendMode::Normal,
    }];
    child
}

fn fixture(has_paper: bool, ordered_only: bool) -> LayoutScene {
    let mut receiver = filled_rect("receiver", 24.0, 24.0, 64.0, 48.0, Color::RED);
    receiver.kind = NodeKind::Frame;
    receiver.rotation = FRAC_PI_2;
    receiver.composite_opacity = 0.5;
    receiver.uses_shader_textures = true;
    receiver.needs_shader_backdrop = true;
    receiver.children.push(child_fill());
    let mut first = shader(FIRST, 1.0);
    first.textures = vec![
        texture("base", ShaderTexture::Object),
        texture("lower", ShaderTexture::Backdrop),
    ];
    let mut outer = shader(OUTER, 0.5);
    let url = if has_paper {
        paper()
    } else {
        "data:image/png;base64,absent!".into()
    };
    outer.textures = vec![
        texture("previous", ShaderTexture::Object),
        texture("paper", ShaderTexture::Image { url: url.into() }),
    ];
    outer.generated_textures = vec![generated("sdf_field", 1, GeneratedShaderInput::SubtreeSdf)];
    let effect = if ordered_only {
        SceneEffectStage::Shader
    } else {
        SceneEffectStage::PenShader
    };
    receiver.effect_stack = vec![
        effect(first),
        SceneEffectStage::Ordinary(Effect::BackgroundBlur { radius: 20.0 }),
        effect(outer),
    ];
    let mut clipped = SceneNode::leaf("clipper", NodeKind::Frame);
    clipped.bounds = Rect::xywh(18.0, 19.0, 78.0, 72.0);
    clipped.clip_content = true;
    clipped.uses_shader_textures = true;
    clipped.needs_shader_backdrop = true;
    clipped.children.push(receiver);
    let mut board = SceneNode::leaf("board", NodeKind::Frame);
    board.bounds = Rect::xywh(17.0, 0.0, 86.0, 96.0);
    board.uses_shader_textures = true;
    board.needs_shader_backdrop = true;
    board.children = vec![
        clipped,
        filled_rect("lower-blue", 17.0, 48.0, 78.0, 30.0, Color::BLUE),
        filled_rect("lower-red", 17.0, 0.0, 78.0, 48.0, Color::RED),
        filled_rect("bounds-mark", 96.0, 91.0, 7.0, 5.0, Color::BLACK),
    ];
    scene_with(vec![board])
}

struct TestPng(PathBuf);

impl TestPng {
    fn new(label: &str) -> Self {
        let pid = std::process::id();
        let tick = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(std::env::temp_dir().join(format!("op-pen-raster-{label}-{pid}-{tick}.png")))
    }

    fn decode(&self) -> (i32, i32, Vec<u8>) {
        decode_rgba(&std::fs::read(&self.0).expect("saved PNG"))
    }
}

impl Drop for TestPng {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn at_doc(image: &(i32, i32, Vec<u8>), bounds: Rect, margin: f32, x: f32, y: f32) -> [u8; 4] {
    pixel_at(
        image,
        ((x - bounds.origin.x + margin) * SCALE).floor() as i32,
        ((y - bounds.origin.y + margin) * SCALE).floor() as i32,
    )
}

fn assert_two_cuts(image: &(i32, i32, Vec<u8>), bounds: Rect, margin: f32) {
    let sample = |x: f32, y: f32| at_doc(image, bounds, margin, 80.0 - y, 16.0 + x);
    assert_eq!(
        sample(-4.0, 3.0),
        [255, 0, 0, 255],
        "ancestor scissor at the rotated output"
    );
    assert_eq!(
        sample(65.0, 20.0),
        [0, 255, 0, 64],
        "output outside the logical rect at one root opacity"
    );
    assert_eq!(sample(72.0, 20.0), [0; 4], "nothing paints beyond V");
    let shaded = sample(31.5, 19.0);
    let blur_only = sample(31.5, 32.0);
    assert!(
        (62..=66).contains(&shaded[1]) && shaded[3] == 255,
        "shader over blur: {shaded:?}"
    );
    assert!(
        blur_only[1] <= 2 && (45..=75).contains(&blur_only[2]) && blur_only[3] == 255,
        "isolated backdrop blur: {blur_only:?}"
    );
    assert!(
        (2 * i32::from(shaded[2]) - i32::from(blur_only[2])).abs() <= 5,
        "compose blur and shader before root opacity: {shaded:?} vs {blur_only:?}"
    );
}

#[test]
fn native_pen_export_saved_page_and_rgba_render_rotated_two_cuts() {
    let scene = fixture(true, false);
    let page = scene.active_page().unwrap();
    let bounds = page_bounds(page).unwrap();
    let path = TestPng::new("page");
    export_raster(&scene, &path.0, RasterFormat::Png, SCALE).unwrap();
    let saved = path.decode();
    assert_eq!((saved.0, saved.1), (172, 192));
    assert_two_cuts(&saved, bounds, 0.0);
    let rgba = render_page_rgba(page, SCALE).unwrap();
    assert_eq!(saved, (rgba.width as i32, rgba.height as i32, rgba.pixels));
    let state = op_editor_core::EditorState::default();
    let file_png = decode_rgba(&render_file_page_png(&state, page, SCALE).unwrap());
    assert_eq!(
        saved, file_png,
        "File PNG also binds the owned target with authored stroke projection"
    );
}

#[test]
fn native_pen_export_saved_padded_node_keeps_original_backdrop_and_transparent_margin() {
    let scene = fixture(true, false);
    let bounds = node_bounds(&scene.active_page().unwrap().children[0]).unwrap();
    let path = TestPng::new("padded");
    export_node_raster_with_margin(&scene, "board", &path.0, RasterFormat::Png, SCALE, MARGIN)
        .unwrap();
    let saved = path.decode();
    assert_eq!((saved.0, saved.1), (197, 217));
    assert_eq!(pixel_at(&saved, 2, 2), [0; 4]);
    assert_eq!(pixel_at(&saved, 195, 216), [0; 4]);
    assert_two_cuts(&saved, bounds, MARGIN);
}

#[test]
fn native_pen_export_missing_late_image_matches_ordered_control() {
    let failed = fixture(false, false);
    let ordered = fixture(false, true);
    let render = |scene: &LayoutScene| {
        decode_rgba(
            &render_page_raster_bytes(scene.active_page().unwrap(), RasterFormat::Png, SCALE)
                .unwrap(),
        )
    };
    assert_eq!(
        render(&failed),
        render(&ordered),
        "no scratch or outer blur from the failed attempt leaked"
    );
    let complete = fixture(true, false);
    assert_ne!(
        render(&failed),
        render(&complete),
        "rollback actually differs from a valid late slot"
    );
}

#[test]
fn native_pen_export_root_generated_fill_binds_at_export_density() {
    let scene = scene_with(vec![child_fill()]);
    let page = scene.active_page().unwrap();
    let rgba = render_page_rgba(page, SCALE).unwrap();
    assert_eq!((rgba.width, rgba.height), (160, 120));
    let image = (rgba.width as i32, rgba.height as i32, rgba.pixels);
    assert_eq!(pixel_at(&image, 15, 15), [0, 255, 0, 191]);
    assert_eq!(pixel_at(&image, 55, 25), [0; 4]);
    // The shader emits yellow only for the 80x60 reflected field and a
    // valid sample. Neither a fixed 2x density nor legacy fallback works.
    let one = render_page_rgba(page, 1.0).unwrap();
    assert_eq!((one.width, one.height), (80, 60));
    assert_eq!(pixel_at(&(80, 60, one.pixels), 7, 7), [255, 255, 0, 191]);
}

#[test]
fn native_pen_export_ordinary_png_matches_legacy_canvas_and_straight_rgba() {
    let mut panel = filled_rect(
        "ordinary",
        -22.0,
        19.0,
        42.0,
        26.0,
        Color::rgb_u8(200, 56, 15),
    );
    panel.composite_opacity = 0.5;
    panel.rotation = 0.17;
    let scene = scene_with(vec![panel]);
    let page = scene.active_page().unwrap();
    let regular = render_page_raster_bytes(page, RasterFormat::Png, SCALE).unwrap();
    let legacy = render_raster_bytes(
        page_bounds(page).unwrap(),
        RasterFormat::Png,
        SCALE,
        0.0,
        |canvas| paint_nodes(canvas, &page.children),
    )
    .unwrap();
    let image = decode_rgba(&regular);
    assert_eq!(image, decode_rgba(&legacy));
    assert_eq!(pixel_at(&image, 0, 0), [0; 4]);
    assert_eq!(pixel_at(&image, image.0 / 2, image.1 / 2)[3], 128);
    let rgba = render_page_rgba(page, SCALE).unwrap();
    assert_eq!(image, (rgba.width as i32, rgba.height as i32, rgba.pixels));
}
