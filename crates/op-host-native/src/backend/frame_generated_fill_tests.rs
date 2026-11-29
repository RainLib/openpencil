//! Actual shared Fill dispatch into Skia. The synthetic shaders make
//! invalid field placement or sampler plumbing visibly fail the probes.

use super::*;
use jian_ops_schema::style::ShaderTexture;
use op_editor_ui::{
    layout_scene::{
        GeneratedShaderInput, NodeKind, SceneFillLayer, SceneGeneratedShaderTexture, SceneNode,
        SceneShader, SceneShaderTexture,
    },
    pen_sdf_painter::FillShaderChild,
    widgets::{canvas_viewport_paint::paint_scene_nodes, pen_sdf_fill::FillSdfPlan, PaintCx},
    Color, ImageBlendMode, Point2D, Rect,
};
use skia_safe::{surfaces, Color as SkColor};

const ORIGIN: Point2D = Point2D::new(7.0, 9.0);
const ZOOM: f32 = 1.5;
const DPR: f32 = 2.0;
const CULL: Rect = Rect::xywh(0.0, 0.0, 160.0, 120.0);
pub(in crate::backend) const FRAME_SIZE: (i32, i32) = (320, 240);
const IMAGE_ID: u64 = 5840;
const RING: &str = r#"// openpencil:pen-texture-extents-v1
uniform float2 size;
uniform float2 field_texelExtent;
uniform float2 detail_texelExtent;
uniform shader field;
uniform shader detail;
half4 main(float2 p) {
    if (size.x != 64.25 || size.y != 48.5
        || field_texelExtent.x != 129 || field_texelExtent.y != 97
        || detail_texelExtent.x != 129 || detail_texelExtent.y != 97) {
        return half4(1, 0, 1, 1);
    }
    if (field.eval(p).r <= 2.0 || detail.eval(float2(31.5, 24.5)).r >= -5.0) {
        return half4(1, 0, 0, 1);
    }
    return half4(0, 1, 0, 1);
}
"#;
const MIXED: &str = r#"// openpencil:pen-texture-extents-v1
uniform float2 prior_texelExtent;
uniform float2 field_texelExtent;
uniform float2 back_texelExtent;
uniform float2 paper_texelExtent;
uniform shader prior;
uniform shader field;
uniform shader back;
uniform shader paper;
half4 main(float2 p) {
    if (prior_texelExtent.x != 96 || prior_texelExtent.y != 72
        || field_texelExtent.x != 64 || field_texelExtent.y != 48
        || back_texelExtent.x != 96 || back_texelExtent.y != 72
        || paper_texelExtent.x != 5 || paper_texelExtent.y != 3) {
        return half4(1, 1, 0, 1);
    }
    if (prior.eval(p).r < 0.9 || field.eval(p).r <= 2.0
        || back.eval(p).b < 0.9 || paper.eval(p).g < 0.9) {
        return half4(1, 0, 1, 1);
    }
    return half4(0, 1, 0, 1);
}
"#;

fn slot(position: usize, name: &str) -> SceneGeneratedShaderTexture {
    SceneGeneratedShaderTexture {
        position,
        name: name.into(),
        input: GeneratedShaderInput::GeometrySdf,
    }
}

fn authored(name: &str, input: ShaderTexture) -> SceneShaderTexture {
    SceneShaderTexture {
        name: name.into(),
        input,
        image_id: IMAGE_ID,
    }
}

fn fill(
    sksl: &str,
    textures: Vec<SceneShaderTexture>,
    generated_textures: Vec<SceneGeneratedShaderTexture>,
    opacity: f32,
) -> SceneFillLayer {
    SceneFillLayer::Shader {
        shader: SceneShader {
            sample_time: None,
            sksl: sksl.into(),
            uniforms: vec![],
            textures,
            generated_textures,
            opacity,
            // A raw SkSL fallback must not paint any magenta.
            fallback: Color::rgb_u8(255, 0, 255),
        },
        blend_mode: ImageBlendMode::Normal,
    }
}

fn solid(color: Color) -> SceneFillLayer {
    SceneFillLayer::Solid {
        color,
        blend_mode: ImageBlendMode::Normal,
    }
}

fn ring() -> SceneNode {
    let mut node = SceneNode::leaf("ring", NodeKind::Path);
    node.bounds = Rect::xywh(12.0, 16.0, 64.25, 48.5);
    // Same winding for both contours. The hole must be negative in the
    // detached field and absent from the output paint.
    node.svg_path = Some("M0 0 H64.25 V48.5 H0 Z M15.5 12.25 H48.25 V36.75 H15.5 Z".into());
    node.even_odd_fill = true;
    node.fill_layers = vec![fill(
        RING,
        vec![],
        vec![slot(0, "field"), slot(1, "detail")],
        0.5,
    )];
    node.uses_shader_textures = true;
    node
}

fn paint_scene(frame: &mut dyn RenderBackend, nodes: &[SceneNode]) {
    paint_scene_nodes(&mut PaintCx { backend: frame }, nodes, ORIGIN, ZOOM, CULL);
}

pub(in crate::backend) fn paint_ring_scene(
    surface: &mut Surface,
    resources: &Rc<NativeFrameResources>,
    enabled: bool,
) {
    let canvas = surface.canvas();
    canvas.clear(SkColor::BLUE);
    canvas.scale((DPR, DPR));
    canvas.clip_rect(skia_safe::Rect::from_wh(117.0, 112.0), None, Some(false));
    let state = canvas_state(canvas);
    let mut frame = NativeFrameBackend::from_surface(resources, surface);
    if enabled {
        frame.with_generated_fills(|frame| paint_scene(frame, &[ring()]));
    } else {
        paint_scene(&mut frame, &[ring()]);
    }
    assert_eq!(canvas_state(frame.canvas), state);
}

pub(in crate::backend) fn ring_points() -> [(i32, i32); 4] {
    [
        sample(12.0 + 9.5, 16.0 + 24.5),
        sample(12.0 + 55.5, 16.0 + 24.5),
        sample(12.0 + 31.5, 16.0 + 24.5),
        sample(12.0 + 63.5, 16.0 + 24.5),
    ]
}

pub(in crate::backend) fn assert_ring_pixels([left, right, hole, clipped]: [SkColor; 4]) {
    for ink in [left, right] {
        assert!(
            ink.a() == 255
                && ink.r() <= 2
                && (126..=129).contains(&ink.g())
                && (126..=129).contains(&ink.b()),
            "green at one fill opacity over blue: {ink:?}"
        );
    }
    assert_eq!(hole, SkColor::BLUE);
    assert_eq!(clipped, SkColor::BLUE);
}

fn canvas_state(canvas: &Canvas) -> (Matrix, Option<skia_safe::IRect>, usize) {
    (
        canvas.local_to_device_as_3x3(),
        canvas.device_clip_bounds(),
        canvas.save_count(),
    )
}

fn sample(x: f32, y: f32) -> (i32, i32) {
    (
        ((ORIGIN.x + x * ZOOM) * DPR).floor() as i32,
        ((ORIGIN.y + y * ZOOM) * DPR).floor() as i32,
    )
}

#[test]
fn actual_native_generated_ring_uses_detached_coverage_clip_and_retained_shader() {
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    for enabled in [false, true, true] {
        let mut surface = surfaces::raster_n32_premul(FRAME_SIZE).unwrap();
        paint_ring_scene(&mut surface, &resources, enabled);
        let snapshot = surface.image_snapshot();
        let pixels = snapshot.peek_pixels().unwrap();
        let colors = ring_points().map(|point| pixels.get_color(point));
        if enabled {
            assert_ring_pixels(colors);
        } else {
            assert_eq!(
                colors,
                [SkColor::BLUE; 4],
                "a surface alone does not enter the port"
            );
        }
        assert_eq!(
            resources.backend_mut().shader_compile_count(),
            u64::from(enabled)
        );
    }
}

#[test]
fn entered_native_port_does_not_paint_an_unrelated_surface() {
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    let mut root = surfaces::raster_n32_premul(FRAME_SIZE).unwrap();
    root.canvas().clear(SkColor::RED);
    root.canvas().scale((DPR, DPR));
    let mut foreign = surfaces::raster_n32_premul(FRAME_SIZE).unwrap();
    let mut frame = NativeFrameBackend::from_surface(&resources, &mut root);
    frame.with_generated_fills(|_| paint_ring_scene(&mut foreign, &resources, false));
    let root = root.image_snapshot();
    let foreign = foreign.image_snapshot();
    assert_eq!(resources.backend_mut().shader_compile_count(), 0);
    assert_eq!(
        ring_points().map(|p| root.peek_pixels().unwrap().get_color(p)),
        [SkColor::RED; 4],
    );
    assert_eq!(
        ring_points().map(|p| foreign.peek_pixels().unwrap().get_color(p)),
        [SkColor::BLUE; 4],
    );
}

fn mixed_scene(shader: bool) -> [SceneNode; 2] {
    let mut front = SceneNode::leaf("mixed", NodeKind::Rect);
    front.bounds = Rect::xywh(24.0, 24.0, 32.0, 24.0);
    front.uses_shader_textures = true;
    front.needs_shader_backdrop = true;
    front.fill_layers.push(solid(Color {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 0.25,
    }));
    if shader {
        front.fill_layers.push(fill(
            MIXED,
            vec![
                authored("prior", ShaderTexture::PreviousFill),
                authored("back", ShaderTexture::Backdrop),
                authored(
                    "paper",
                    ShaderTexture::Image {
                        url: "fixture.png".into(),
                    },
                ),
            ],
            vec![slot(1, "field")],
            1.0,
        ));
    }
    front.fill_layers.push(solid(Color::RED));

    let mut backdrop = SceneNode::leaf("only-this-is-backdrop", NodeKind::Rect);
    backdrop.bounds = Rect::xywh(26.0, 26.0, 17.0, 16.0);
    backdrop.fill = Some(Color::BLUE);
    [front, backdrop]
}

fn mixed_pixels(shader: bool, image_present: bool) -> Vec<SkColor> {
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    if image_present {
        let mut bitmap = surfaces::raster_n32_premul((5, 3)).unwrap();
        bitmap.canvas().clear(SkColor::GREEN);
        resources
            .backend_mut()
            .install_raster_image(IMAGE_ID, bitmap.image_snapshot(), u32::MAX);
    }
    let mut surface = surfaces::raster_n32_premul(FRAME_SIZE).unwrap();
    let canvas = surface.canvas();
    canvas.clear(SkColor::BLACK);
    canvas.scale((DPR, DPR));
    canvas.clip_rect(
        skia_safe::Rect::from_xywh(4.0, 5.0, 71.0, 108.0),
        None,
        Some(false),
    );
    let state = canvas_state(canvas);
    let mut frame = NativeFrameBackend::from_surface(&resources, &mut surface);
    frame.with_generated_fills(|frame| paint_scene(frame, &mixed_scene(shader)));
    assert_eq!(canvas_state(frame.canvas), state);
    let snapshot = surface.image_snapshot();
    let pixels = snapshot.peek_pixels().unwrap();
    (0..FRAME_SIZE.1)
        .flat_map(|y| (0..FRAME_SIZE.0).map(move |x| (x, y)))
        .map(|point| pixels.get_color(point))
        .collect()
}

#[test]
fn actual_native_mixed_fill_uses_distinct_children_and_missing_bitmap_is_atomic() {
    let complete = mixed_pixels(true, true);
    let missing = mixed_pixels(true, false);
    let control = mixed_pixels(false, false);
    assert_eq!(
        missing, control,
        "a missing last child leaves exactly the ordinary layers"
    );
    let at =
        |pixels: &[SkColor], point: (i32, i32)| pixels[(point.1 * FRAME_SIZE.0 + point.0) as usize];
    let target = sample(35.0, 36.0);
    let ink = at(&complete, target);
    assert!(
        ink.r() <= 2 && (188..=193).contains(&ink.g()) && (62..=65).contains(&ink.b()),
        "a valid field and three actual inputs painted below the upper blue fill: {ink:?}"
    );
    let preserved = at(&missing, target);
    assert!(
        preserved.g() <= 2
            && (188..=193).contains(&preserved.r())
            && (62..=65).contains(&preserved.b())
    );
    assert_eq!(
        at(&complete, sample(54.0, 36.0)),
        SkColor::BLACK,
        "root scissor retained"
    );
}

#[test]
fn native_generated_fill_rejects_wrong_extent_and_order_without_state_changes() {
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    let mut surface = surfaces::raster_n32_premul(FRAME_SIZE).unwrap();
    surface.canvas().clear(SkColor::BLUE);
    let mut frame = NativeFrameBackend::from_surface(&resources, &mut surface);
    let port = frame.generated_fill.as_ref().unwrap().clone();
    let node = ring();
    let plan = FillSdfPlan::for_vector(&node, DPR).unwrap();
    for (extent, names) in [
        ([128.0, 97.0], ["field", "detail"]),
        ([129.0, 97.0], ["detail", "field"]),
    ] {
        let uniforms: &[(&str, &[f32])] = &[
            ("size", &[64.25, 48.5]),
            ("field_texelExtent", &extent),
            ("detail_texelExtent", &[129.0, 97.0]),
        ];
        let children = names.map(|name| FillShaderChild {
            name,
            input: FillShaderInput::GeometrySdf,
            extent_uniform: texture_extent_uniform(RING, name),
        });
        frame.with_generated_fills(|frame| {
            frame.save();
            frame.clip_rect(Rect::xywh(0.0, 0.0, 50.0, 70.0));
            let state = canvas_state(frame.canvas);
            assert!(!port.draw_generated_fill(
                frame,
                &GeneratedFill {
                    bounds: node.bounds,
                    zoom: 1.0,
                    plan: &plan,
                    sksl: RING,
                    uniforms,
                    children: &children,
                    opacity: 1.0,
                    blend: ImageBlendMode::Normal,
                }
            ));
            assert_eq!(canvas_state(frame.canvas), state);
            frame.restore();
        });
    }
    let snapshot = surface.image_snapshot();
    let pixels = snapshot.peek_pixels().unwrap();
    assert!((0..FRAME_SIZE.1)
        .all(|y| (0..FRAME_SIZE.0).all(|x| pixels.get_color((x, y)) == SkColor::BLUE)));
}
