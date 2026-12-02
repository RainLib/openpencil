//! Synthetic projected nodes, through the actual shared scene painter into
//! Skia. Diagnostic shader colors keep bind problems visible in readback.

use super::*;
use jian_ops_schema::style::ShaderTexture;
use op_editor_ui::{
    layout_scene::{
        Effect, GeneratedShaderInput, NodeKind, SceneEffectStage, SceneFillLayer,
        SceneGeneratedShaderTexture, SceneNode, SceneShader, SceneShaderTexture,
    },
    widgets::{canvas_viewport_paint::paint_scene_nodes, PaintCx},
    Color as OpColor, Point2D, Rect as OpRect,
};
use skia_safe::surfaces;

const DPR: f32 = 2.0;
const ZOOM: f32 = 1.5;
const ORIGIN: Point2D = Point2D::new(12.0, 9.0);
const CULL: OpRect = OpRect::xywh(0.0, 0.0, 176.0, 136.0);
const PAPER: u64 = 24922;
pub(in crate::backend) const SIZE: (i32, i32) = (352, 272);

const CHILD_FILL: &str = r#"
uniform shader geometry;
half4 main(float2 p) {
    if (geometry.eval(p).r < 1.0) return half4(1, 0, 1, 1);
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
    if (size.x != 64 || size.y != 48
        || base_texelExtent.x != 128 || base_texelExtent.y != 96
        || lower_texelExtent.x != 128 || lower_texelExtent.y != 96) {
        return half4(1, 0, 1, 1);
    }
    // This overflowing AA child is outside the real ancestor clip.
    // Its generated Fill and local alpha must survive the Object replay.
    half4 c = base.eval(float2(-4.5, 0.5));
    half edge = base.eval(float2(6.25, -3)).a;
    if (c.g < 0.70 || c.a > 0.79 || c.r > 0.02
        || edge < 0.12 || edge > 0.64
        || base.eval(float2(-5, 25)).a > 0.02
        || base.eval(float2(-15, 0)).a > 0.02
        || base.eval(float2(15, 20)).r < 0.95) {
        return half4(1, 0, 1, 1);
    }
    // Backdrop belongs to the original receiver, not the Object scratch,
    // the root editor chrome, or an already-applied outer backdrop blur.
    half4 left = lower.eval(float2(31, 25));
    half4 right = lower.eval(float2(52, 25));
    if (left.r < 0.97 || left.b > 0.02 || right.b < 0.97
        || lower.eval(float2(-15, 25)).r < 0.97) {
        return half4(1, 0, 1, 1);
    }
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
        || paper_texelExtent.x != 5 || paper_texelExtent.y != 3) {
        return half4(1, 0, 1, 1);
    }
    if (previous.eval(float2(24, 22)).b < 0.97
        || previous.eval(float2(-6, 36)).a > 0.02
        || sdf_field.eval(float2(24, 22)).r < 5.0
        || sdf_field.eval(float2(-6, 36)).r > -3.0
        || paper.eval(float2(7.5, -1.5)).g < 0.97) {
        return half4(1, 0, 1, 1);
    }
    if (p.y >= 27 && p.y <= 41) return half4(0);
    return half4(0, 1, 0, 1);
}
"#;

fn shape(id: &str, bounds: OpRect, color: OpColor) -> SceneNode {
    let mut node = SceneNode::leaf(id, NodeKind::Rect);
    node.bounds = bounds;
    node.fill = Some(color);
    node
}

fn shader(sksl: &str, opacity: f32) -> SceneShader {
    SceneShader {
        sksl: sksl.into(),
        sample_time: None,
        uniforms: vec![],
        textures: vec![],
        generated_textures: vec![],
        opacity,
        fallback: OpColor::rgb_u8(255, 0, 255),
    }
}

fn authored(name: &str, input: ShaderTexture, image_id: u64) -> SceneShaderTexture {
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

fn nodes(blur: bool) -> [SceneNode; 3] {
    let mut child = SceneNode::leaf("overflow-path", NodeKind::Path);
    child.bounds = OpRect::xywh(13.0, 17.0, 80.0, 60.0);
    child.svg_path = Some("M0 0 H17.25 V18 H0 Z M45 24 H80 V60 H45 Z".into());
    child.composite_opacity = 0.75;
    child.uses_shader_textures = true;
    let mut fill = shader(CHILD_FILL, 1.0);
    fill.generated_textures = vec![generated("geometry", 0, GeneratedShaderInput::GeometrySdf)];
    child.fill_layers = vec![SceneFillLayer::Shader {
        shader: fill,
        blend_mode: ImageBlendMode::Normal,
    }];

    let mut node = shape(
        "receiver",
        OpRect::xywh(24.0, 24.0, 64.0, 48.0),
        OpColor::RED,
    );
    node.kind = NodeKind::Frame;
    node.composite_opacity = 0.5;
    node.uses_shader_textures = true;
    node.needs_shader_backdrop = true;
    node.children.push(child);
    let mut first = shader(FIRST, 1.0);
    first.textures = vec![
        authored("base", ShaderTexture::Object, 0),
        authored("lower", ShaderTexture::Backdrop, 0),
    ];
    let mut last = shader(OUTER, 0.5);
    last.textures = vec![
        authored("previous", ShaderTexture::Object, 0),
        authored(
            "paper",
            ShaderTexture::Image {
                url: "synthetic.png".into(),
            },
            PAPER,
        ),
    ];
    last.generated_textures = vec![generated("sdf_field", 1, GeneratedShaderInput::SubtreeSdf)];
    node.effect_stack = vec![
        SceneEffectStage::PenShader(first),
        SceneEffectStage::PenShader(last),
    ];
    if blur {
        node.effect_stack.insert(
            1,
            SceneEffectStage::Ordinary(Effect::BackgroundBlur { radius: 20.0 }),
        );
    }

    let mut ancestor = SceneNode::leaf("ancestor-scissor", NodeKind::Frame);
    ancestor.bounds = OpRect::xywh(28.0, 13.0, 100.0, 72.0);
    ancestor.clip_content = true;
    ancestor.needs_shader_backdrop = true;
    ancestor.uses_shader_textures = true;
    ancestor.children.push(node);
    [
        ancestor,
        shape(
            "lower-blue",
            OpRect::xywh(56.0, 0.0, 54.0, 83.0),
            OpColor::BLUE,
        ),
        shape(
            "lower-red",
            OpRect::xywh(0.0, 0.0, 110.0, 83.0),
            OpColor::RED,
        ),
    ]
}

pub(in crate::backend) fn resources(bitmap: bool) -> Rc<super::super::NativeFrameResources> {
    use super::super::NativeFrameResources;
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(DPR));
    if bitmap {
        let mut surface = surfaces::raster_n32_premul((5, 3)).unwrap();
        surface.canvas().clear(Color::RED);
        let mut paint = Paint::default();
        paint.set_color(Color::GREEN);
        surface
            .canvas()
            .draw_rect(Rect::from_xywh(2.0, 1.0, 1.0, 1.0), &paint);
        resources
            .backend_mut()
            .install_raster_image(PAPER, surface.image_snapshot(), u32::MAX);
    }
    resources
}

pub(in crate::backend) fn paint_fixture(
    surface: &mut Surface,
    resources: &Rc<super::super::NativeFrameResources>,
    scoped: bool,
    blur: bool,
) {
    let canvas = surface.canvas();
    canvas.clear(Color::WHITE);
    canvas.scale((DPR, DPR));
    // The explicit scene color layer has a non-zero device origin. The
    // V rectangle still fits; the later ancestor clip hides some of it.
    canvas.clip_rect(Rect::from_xywh(8.0, 11.0, 157.0, 116.0), None, Some(false));
    let state = canvas_state(canvas);
    let mut frame = NativeFrameBackend::from_surface(resources, surface);
    let draw = |frame: &mut NativeFrameBackend<'_>| {
        paint_scene_nodes(
            &mut PaintCx { backend: frame },
            &nodes(blur),
            ORIGIN,
            ZOOM,
            CULL,
        );
    };
    if scoped {
        frame.with_editor_scene_painters(ZOOM, draw);
    } else {
        frame.with_generated_fills(draw);
    }
    assert_eq!(canvas_state(frame.canvas), state);
}

fn canvas_state(canvas: &Canvas) -> (Matrix, Option<IRect>, usize) {
    (
        canvas.local_to_device_as_3x3(),
        canvas.device_clip_bounds(),
        canvas.save_count(),
    )
}

fn doc_to_device(x: f32, y: f32) -> (i32, i32) {
    (
        ((ORIGIN.x + x * ZOOM) * DPR).floor() as i32,
        ((ORIGIN.y + y * ZOOM) * DPR).floor() as i32,
    )
}

pub(in crate::backend) fn probes() -> [(i32, i32); 6] {
    [
        doc_to_device(20.0, 27.0), // clipped by ancestor, original red
        doc_to_device(91.5, 44.0), // outside L, inside V
        doc_to_device(55.5, 43.0), // blur plus shader, on sharp red side
        doc_to_device(55.5, 56.0), // only blur at the corresponding point
        doc_to_device(96.0, 44.0), // outside V, original blue
        (9, 32),                   // outside device clip, original white
    ]
}

pub(in crate::backend) fn assert_fixture(
    [clipped, padded, shaded, only_blur, outside, scissor]: [Color; 6],
    blur: bool,
) {
    assert_eq!(
        clipped,
        Color::RED,
        "device output still honors ancestor clip"
    );
    assert_eq!(outside, Color::BLUE, "effect output is limited to V");
    assert_eq!(scissor, Color::WHITE, "unchanged device clip");
    assert!(
        padded.a() == 255
            && padded.r() <= 2
            && (62..=66).contains(&padded.g())
            && (189..=193).contains(&padded.b()),
        "two cuts, full V, and one root opacity: {padded:?}"
    );
    assert!(
        shaded.a() == 255 && (62..=66).contains(&shaded.g()),
        "unclipped shader output: {shaded:?}"
    );
    if blur {
        assert!(
            only_blur.a() == 255 && only_blur.g() <= 2 && (45..=75).contains(&only_blur.b()),
            "outer blur samples sharp lower scene before the shader: {only_blur:?}"
        );
        assert!(
            (2 * i32::from(shaded.b()) - i32::from(only_blur.b())).abs() <= 5,
            "shader and outer blur form one node before root alpha: {shaded:?}, {only_blur:?}"
        );
    } else {
        assert_eq!(only_blur, Color::RED);
        assert!(shaded.b() <= 2);
    }
}

#[test]
fn native_pen_effect_raster_two_cuts_use_full_object_f16_and_original_backdrop() {
    let resources = resources(true);
    for blur in [false, true, true] {
        let mut surface = surfaces::raster_n32_premul(SIZE).unwrap();
        paint_fixture(&mut surface, &resources, true, blur);
        let image = surface.image_snapshot();
        let view = image.peek_pixels().unwrap();
        assert_fixture(probes().map(|p| view.get_color(p)), blur);
        assert_eq!(
            resources.backend_mut().shader_compile_count(),
            3,
            "same Fill and two Effect programs retained"
        );
    }
}

#[test]
fn native_pen_effect_raster_late_missing_image_leaves_exact_ordered_fallback() {
    let capture = |scoped| {
        let resources = resources(false);
        let mut surface = surfaces::raster_n32_premul(SIZE).unwrap();
        paint_fixture(&mut surface, &resources, scoped, true);
        let image = surface.image_snapshot();
        let view = image.peek_pixels().unwrap();
        (0..SIZE.1)
            .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
            .map(|p| view.get_color(p))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        capture(true),
        capture(false),
        "the failed outer cut may not leak any scratch or backdrop paint"
    );
}

#[test]
fn native_pen_effect_raster_bare_and_mask_targets_keep_the_old_route() {
    // A distinct shared shader must not use the Pen scope in a legacy
    // mask source. Tick once after restore to also prove scope recovery.
    let resources = resources(true);
    let mut surface = surfaces::raster_n32_premul(SIZE).unwrap();
    let mut frame = NativeFrameBackend::from_surface(&resources, &mut surface);
    let port = frame.generated_fill.as_ref().unwrap().clone();
    let mut shape = shape(
        "mask-state",
        OpRect::xywh(24.0, 24.0, 64.0, 48.0),
        OpColor::RED,
    );
    let sksl = "half4 main(float2 p) { return half4(0, 1, 0, 1); }";
    shape.effect_stack = vec![SceneEffectStage::PenShader(shader(sksl, 1.0))];
    let plan = op_editor_ui::widgets::canvas_viewport_paint::PenEffectPlan::for_node(&shape, None)
        .unwrap();
    let capture = plan.capture(PenEffectScale::Raster(DPR)).unwrap();
    let draw = PenEffectDraw {
        receiver: &shape.id,
        cut_index: 0,
        bounds: shape.bounds,
        logical_origin: shape.bounds.origin,
        zoom: 1.0,
        capture,
        painter_to_capture: capture
            .painter_to_capture(shape.bounds.origin.to_array(), 1.0)
            .unwrap(),
        field: None,
        sksl,
        uniforms: &[],
        children: &[],
        shader_opacity: 1.0,
        composition: PenEffectComposition::Outer {
            opacity: 1.0,
            blend: ImageBlendMode::Normal,
            backdrop: None,
        },
    };
    assert!(!port.draw_pen_effect(&mut frame, &draw, None));
    frame.with_editor_scene_painters(1.0, |frame| {
        frame.push_mask_source_layer(false);
        let state = canvas_state(frame.canvas);
        assert!(!port.draw_pen_effect(frame, &draw, None));
        assert_eq!(canvas_state(frame.canvas), state);
        frame.restore();
        assert!(port.draw_pen_effect(frame, &draw, None));
    });
}

#[test]
fn native_pen_effect_raster_root_blends_the_completed_shader_once() {
    let resources = resources(false);
    let mut surface = surfaces::raster_n32_premul(SIZE).unwrap();
    surface.canvas().clear(Color::BLUE);
    let mut frame = NativeFrameBackend::from_surface(&resources, &mut surface);
    let mut node = shape(
        "blended",
        OpRect::xywh(24.0, 24.0, 64.0, 48.0),
        OpColor::RED,
    );
    node.blend_mode = ImageBlendMode::Multiply;
    node.composite_opacity = 0.5;
    node.effect_stack = vec![SceneEffectStage::PenShader(shader(
        "half4 main(float2 p) { return half4(0, 1, 0, 1); }",
        0.5,
    ))];
    frame.with_editor_scene_painters(1.0, |frame| {
        paint_scene_nodes(
            &mut PaintCx { backend: frame },
            &[node],
            Point2D::ZERO,
            1.0,
            CULL,
        );
    });
    let image = surface.image_snapshot();
    let pixels = image.peek_pixels().unwrap();
    let ink = pixels.get_color((40, 40));
    assert!(
        ink.a() == 255 && ink.r() == 0 && ink.g() == 0 && (189..=193).contains(&ink.b()),
        "one multiply at effective alpha 0.25: {ink:?}"
    );
}

#[test]
fn native_pen_effect_raster_detached_descendant_does_not_sample_scratch_backdrop() {
    let resources = resources(false);
    let mut child = shape(
        "child-backdrop",
        OpRect::xywh(18.0, 18.0, 32.0, 30.0),
        OpColor::RED,
    );
    child.uses_shader_textures = true;
    child.needs_shader_backdrop = true;
    let mut material = shader(
        r#"
        uniform shader field;
        uniform shader background;
        half4 main(float2 p) {
            if (field.eval(float2(12, 11)).r > 2 && background.eval(float2(3, 3)).b > 0.95)
                return half4(0, 1, 0, 1);
            return half4(1, 0, 1, 1);
        }
    "#,
        1.0,
    );
    material
        .textures
        .push(authored("background", ShaderTexture::Backdrop, 0));
    material
        .generated_textures
        .push(generated("field", 0, GeneratedShaderInput::SubtreeSdf));
    child
        .effect_stack
        .push(SceneEffectStage::PenShader(material));
    let mut parent = shape(
        "source-parent",
        OpRect::xywh(8.0, 8.0, 84.0, 65.0),
        OpColor::BLUE,
    );
    parent.kind = NodeKind::Frame;
    parent.uses_shader_textures = true;
    parent.needs_shader_backdrop = true;
    parent.children.push(child);
    for (detached, expected) in [(false, Color::GREEN), (true, Color::RED)] {
        if detached {
            let mut identity = shader(
                "uniform shader object; half4 main(float2 p) { return object.eval(p); }",
                1.0,
            );
            identity
                .textures
                .push(authored("object", ShaderTexture::Object, 0));
            parent
                .effect_stack
                .push(SceneEffectStage::PenShader(identity));
        }
        let mut surface = surfaces::raster_n32_premul(SIZE).unwrap();
        surface.canvas().scale((DPR, DPR));
        let mut frame = NativeFrameBackend::from_surface(&resources, &mut surface);
        frame.with_editor_scene_painters(1.0, |frame| {
            paint_scene_nodes(
                &mut PaintCx { backend: frame },
                std::slice::from_ref(&parent),
                Point2D::ZERO,
                1.0,
                CULL,
            );
        });
        let image = surface.image_snapshot();
        let ink = image.peek_pixels().unwrap().get_color((50, 50));
        assert_eq!(
            ink, expected,
            "green needs an original lower scene, not detached blue pixels"
        );
    }
}
