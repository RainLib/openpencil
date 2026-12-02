use super::*;
use crate::layout_scene::{BlurEffect, DropShadow, Effect, NodeKind};
use crate::Color;

fn pen(label: &str) -> SceneEffectStage {
    SceneEffectStage::PenShader(SceneShader {
        sample_time: None,
        sksl: label.to_owned(),
        uniforms: vec![],
        textures: vec![],
        generated_textures: vec![],
        opacity: 1.0,
        fallback: Color::WHITE,
    })
}

fn shape(id: &str, bounds: Rect) -> SceneNode {
    let mut node = SceneNode::leaf(id, NodeKind::Frame);
    node.bounds = bounds;
    node
}

fn ordinary(effect: Effect) -> SceneEffectStage {
    SceneEffectStage::Ordinary(effect)
}

#[test]
fn entire_visual_crop_survives_binding_cut_camera_zoom_and_root_transform() {
    let mut node = shape("receiver", Rect::xywh(90.0, 130.0, 64.0, 48.0));
    node.children
        .push(shape("overhang", Rect::xywh(79.0, 123.0, 80.0, 60.0)));
    node.flip_x = true;
    node.rotation = 0.7;
    node.composite_opacity = 0.2;
    node.effect_stack = vec![pen("first"), pen("second")];
    let plan = PenEffectPlan::for_node(&node, None).unwrap();
    let previous = plan.before(plan.outermost().index).unwrap();
    assert_eq!(plan.outermost().shader.sksl, "second");
    assert_eq!(previous.shader.sksl, "first");
    assert!(plan.before(previous.index).is_none());
    assert_eq!(plan.domain().resolution(), [64.0, 48.0]);
    assert_eq!(
        plan.domain().output(),
        LocalRect {
            origin: [-11.0, -7.0],
            size: [80.0, 60.0]
        }
    );
    assert_eq!(
        plan.output_in_painter(Point2D::new(92.0, 144.0), 4.0),
        Some(Rect::xywh(48.0, 116.0, 320.0, 240.0))
    );

    let full = plan.capture(PenEffectScale::Raster(2.0)).unwrap();
    assert_eq!(full.pixels(), [160, 120]);
    assert_eq!(full.virtual_extent(), Some([128, 96]));
    assert_eq!(
        full.image_to_fragment(),
        full.field().unwrap().image_to_fragment()
    );
    let zoomed = plan
        .capture(PenEffectScale::Canvas {
            zoom: 0.2,
            dpr: 2.0,
        })
        .unwrap();
    assert_eq!(zoomed.pixels(), [40, 30]);
    assert_eq!(zoomed.virtual_extent(), Some([32, 24]));
    assert_eq!(zoomed.domain(), full.domain());
    assert!(plan
        .capture(PenEffectScale::Canvas {
            zoom: 0.0,
            dpr: 2.0
        })
        .is_none());
    assert!(plan.output_in_painter(Point2D::ZERO, f32::NAN).is_none());
}

#[test]
fn detached_visual_crop_respects_child_mirroring_rotation_visibility_and_intrinsic_clip() {
    let mut node = shape("receiver", Rect::xywh(10.0, 20.0, 60.0, 40.0));
    let mut child = shape("turn", Rect::xywh(4.0, 28.0, 12.0, 20.0));
    child.rotation = std::f32::consts::FRAC_PI_2;
    child.flip_y = true;
    let mut hidden = shape("gone", Rect::xywh(-2000.0, -2000.0, 4.0, 4.0));
    hidden.hidden = true;
    let ignored = shape("ignore", Rect::xywh(6000.0, 6000.0, 4.0, 4.0));
    node.children.extend([child, hidden, ignored]);
    node.effect_stack.push(pen("only"));
    let domain = PenEffectPlan::for_node(&node, Some("ignore"))
        .unwrap()
        .domain();
    assert_eq!(
        domain.output(),
        LocalRect {
            origin: [-10.0, 0.0],
            size: [70.0, 40.0]
        }
    );
    node.clip_content = true;
    let domain = PenEffectPlan::for_node(&node, Some("ignore"))
        .unwrap()
        .domain();
    assert_eq!(
        domain.output(),
        LocalRect {
            origin: [0.0, 0.0],
            size: [60.0, 40.0]
        }
    );
}

fn shadow(offset_x: f32, offset_y: f32, blur: f32) -> SceneEffectStage {
    ordinary(Effect::DropShadow(DropShadow {
        offset_x,
        offset_y,
        blur,
        inner: false,
        color: Color::BLACK,
        blend_mode: crate::ImageBlendMode::Normal,
    }))
}

#[test]
fn pen_blurs_combine_variance_and_shadows_expand_one_original_silhouette() {
    let mut node = shape("receiver", Rect::xywh(100.0, 200.0, 60.0, 40.0));
    node.effect_stack = vec![
        ordinary(Effect::Blur(BlurEffect { radius: 6.0 })),
        shadow(-7.0, 0.0, 4.0),
        pen("active"),
        shadow(8.0, -3.0, 2.0),
        ordinary(Effect::Blur(BlurEffect { radius: 8.0 })),
        ordinary(Effect::BackgroundBlur { radius: 30.0 }),
    ];
    let plan = PenEffectPlan::for_node(&node, None).unwrap();
    assert_eq!(plan.outermost().index, 2);
    assert!(plan.before(2).is_none());
    assert_eq!(plan.source_layer_sigma(), 5.0);
    assert_eq!(plan.outer_backdrop_sigma(), 15.0);
    assert_eq!(
        plan.domain().output(),
        LocalRect {
            origin: [-28.0, -21.0],
            size: [114.0, 82.0]
        }
    );

    let native = match pen("native") {
        SceneEffectStage::PenShader(shader) => SceneEffectStage::Shader(shader),
        _ => unreachable!(),
    };
    node.effect_stack.push(native);
    assert!(
        PenEffectPlan::for_node(&node, None).is_none(),
        "keep the mixed authored stack ordered"
    );
}
