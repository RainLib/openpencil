//! Multi-layer fill painter for layout-scene nodes.

use crate::layout_scene::{SceneFillLayer, SceneGradient, SceneNode, SceneShader};
use crate::pen_sdf_painter;
use crate::render_backend::{TextureBlend, TextureComposite, TextureLayer};
use crate::widgets::canvas_text_edit::TextEditLayout;
use crate::widgets::canvas_viewport_image::paint_image_node;
use crate::widgets::canvas_viewport_overlay::{
    paint_gradient_rect, paint_node_stroke, paint_shader_rect, scaled_non_uniform_corner_radii,
};
use crate::widgets::pen_sdf_fill::FillSdfPlan;
use crate::widgets::texture_paint::{
    accepts_fill_geometry, generated_fill_uses_capture, paint_generated_fill, paint_shader,
    prepare_images, with_layer,
};
use crate::widgets::PaintCx;
use crate::{ImageBlendMode, Rect};
use jian_ops_schema::style::ShaderTexture;
use std::sync::Arc;

/// Paint the complete front-to-back fill stack and then the node outline.
/// Returns `false` for legacy scenes whose single-fill fields should be used.
pub(super) fn paint_fill_layers_then_stroke(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    world_rect: Rect,
    zoom: f32,
) -> bool {
    let painted = paint_fill_layers(cx, node, world_rect, zoom);
    if painted {
        paint_node_stroke(cx, node, world_rect, zoom);
    }
    painted
}

/// Paint the complete front-to-back fill stack without the node outline.
/// Recursing containers call this before children and paint their outline
/// after restoring any child clip.
pub(super) fn paint_fill_layers(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    world_rect: Rect,
    zoom: f32,
) -> bool {
    let target = FillTarget {
        bounds: world_rect,
        zoom,
        clip: None,
        text: None,
    };
    paint_fill_stack(cx, node, target, None, |cx, layer| {
        paint_rect_fill_layer(cx, node, layer, world_rect, zoom);
    })
    .is_some()
}

/// Install the shape clip on the actual fill target, including the texture
/// capture. Clipping only the final blit would let a shader sample paint from
/// outside the path/ellipse before the final clip discarded those pixels.
pub(super) fn paint_clipped_fill_layers_with(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    world_rect: Rect,
    zoom: f32,
    clip: impl Fn(&mut dyn crate::RenderBackend),
    paint_layer: impl FnMut(&mut PaintCx<'_>, &SceneFillLayer),
) -> bool {
    let target = FillTarget {
        bounds: world_rect,
        zoom,
        clip: Some(&clip),
        text: None,
    };
    paint_fill_stack(cx, node, target, None, paint_layer).is_some()
}

/// Paint a text fill stack in its local box, then clip the assembled paint
/// once to rasterized glyph coverage. The ordinary text path remains the
/// fallback for painters that do not support pixel masks. Applying the mask
/// inside the texture capture preserves the parent's backdrop for a sampler.
pub(super) fn paint_text_shader_fills(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    bounds: Rect,
    layout: &TextEditLayout,
    mut glyphs: impl FnMut(&mut PaintCx<'_>),
) -> bool {
    if !node
        .fill_layers
        .iter()
        .any(|layer| matches!(layer, SceneFillLayer::Shader { .. }))
        || !cx.backend.supports_pixel_masks()
        || !bounds.size.is_finite()
        || bounds.size.min_element() <= 0.0
    {
        return false;
    }
    let mut mask = |cx: &mut PaintCx<'_>| {
        cx.backend.push_mask_source_layer(false);
        glyphs(cx);
        cx.backend.restore();
    };
    // Text is already drawn through the viewport's doc-space transform.
    let target = FillTarget {
        bounds,
        zoom: 1.0,
        clip: None,
        text: Some(layout),
    };
    paint_fill_stack(cx, node, target, Some(&mut mask), |cx, layer| {
        paint_rect_fill_layer(cx, node, layer, bounds, 1.0);
    })
    .unwrap_or(false)
}

type ShapeClip<'a> = &'a dyn Fn(&mut dyn crate::RenderBackend);
type CoverageMask<'a> = &'a mut dyn FnMut(&mut PaintCx<'_>);

#[cfg(test)]
mod generated_tests;

struct FillTarget<'a> {
    bounds: Rect,
    zoom: f32,
    clip: Option<ShapeClip<'a>>,
    text: Option<&'a TextEditLayout>,
}

/// `None` selects the legacy painter. `Some(false)` is a resolved stack
/// that did not draw, so only text uses its ordinary glyph fallback.
fn paint_fill_stack(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    target: FillTarget<'_>,
    mut mask: Option<CoverageMask<'_>>,
    mut paint_layer: impl FnMut(&mut PaintCx<'_>, &SceneFillLayer),
) -> Option<bool> {
    if node.fill_layers.is_empty() {
        return None;
    }
    let FillTarget {
        bounds: world_rect,
        zoom,
        clip,
        text,
    } = target;
    let can_plan = node.fill_layers.iter().any(|layer| {
        matches!(layer, SceneFillLayer::Shader { shader, .. } if accepts_fill_geometry(shader))
    });
    let plan = can_plan
        .then(|| pen_sdf_painter::current(cx.backend))
        .flatten()
        .and_then(|scope| match text {
            Some(layout) => FillSdfPlan::for_text(node, layout, scope.camera_dpr),
            None => FillSdfPlan::for_vector(node, scope.camera_dpr),
        });
    let layers = node.fill_layers.iter().filter(|layer| match layer {
        SceneFillLayer::Shader { shader, .. } if !shader.generated_textures.is_empty() => {
            plan.is_some() && accepts_fill_geometry(shader)
        }
        _ => true,
    });
    if layers.clone().next().is_none() {
        return Some(false);
    }
    let needs_capture = |layer: &SceneFillLayer| match layer {
        SceneFillLayer::Shader { shader, .. } if !shader.generated_textures.is_empty() => {
            generated_fill_uses_capture(shader)
        }
        SceneFillLayer::Shader { shader, .. } => shader.has_children(),
        _ => false,
    };
    // A generated stage supplies its own exact output silhouette, so it
    // must not also inherit the legacy winding clip of editable paths.
    let stack_clip = clip.filter(|_| plan.is_none());
    let ordinary_clip = clip.filter(|_| plan.is_some());
    let mut draw =
        |cx: &mut PaintCx<'_>,
         captured: bool,
         paint_layer: &mut dyn FnMut(&mut PaintCx<'_>, &SceneFillLayer)| {
            if let Some(clip) = stack_clip {
                cx.backend.save();
                clip(cx.backend);
            }
            // Canonical fills are front-to-back whereas raster paint goes in reverse.
            let isolate_stack = !captured
                && (mask.is_some()
                    || node.opacity < 1.0
                    || layers
                        .clone()
                        .any(|layer| layer.blend_mode() != ImageBlendMode::Normal));
            if isolate_stack {
                cx.backend
                    .push_composite_layer(world_rect, node.opacity, ImageBlendMode::Normal);
            }
            let mut drew = false;
            for layer in layers.clone().rev() {
                let mode = layer.blend_mode();
                if let SceneFillLayer::Shader { shader, .. } = layer {
                    if !shader.generated_textures.is_empty() {
                        if let Some(plan) =
                            plan.as_ref().filter(|_| captured || !needs_capture(layer))
                        {
                            drew |= paint_generated_fill(cx, shader, world_rect, zoom, mode, plan);
                        }
                        // No raw fallback, even for mixed generated/ordinary children.
                        continue;
                    }
                }
                if let Some(clip) = ordinary_clip {
                    cx.backend.save();
                    clip(cx.backend);
                }
                let isolated =
                    mode != ImageBlendMode::Normal && !(captured && needs_capture(layer));
                if isolated {
                    cx.backend.push_composite_layer(world_rect, 1.0, mode);
                }
                if let SceneFillLayer::Shader { shader, .. } = layer {
                    if !captured && !shader.textures.is_empty() {
                        // Failed capture must never accidentally sample the scene
                        // root as "previous fills". Keep the normal shader fallback.
                        let mut fallback = shader.clone();
                        fallback.textures.clear();
                        paint_layer(
                            cx,
                            &SceneFillLayer::Shader {
                                shader: fallback,
                                blend_mode: mode,
                            },
                        );
                    } else {
                        paint_layer(cx, layer);
                    }
                } else {
                    paint_layer(cx, layer);
                }
                if isolated {
                    cx.backend.restore();
                }
                if ordinary_clip.is_some() {
                    cx.backend.restore();
                }
                drew = true;
            }
            if drew {
                if let Some(mask) = mask.as_deref_mut() {
                    mask(cx);
                }
            }
            if isolate_stack {
                cx.backend.restore();
            }
            if stack_clip.is_some() {
                cx.backend.restore();
            }
            drew
        };
    for layer in layers.clone() {
        if let SceneFillLayer::Shader { shader, .. } = layer {
            prepare_images(cx, shader, world_rect);
        }
    }
    if layers.clone().any(needs_capture) {
        let backdrop = layers.clone().any(|layer| match layer {
            SceneFillLayer::Shader { shader, .. } => shader
                .textures
                .iter()
                .any(|t| matches!(t.input, ShaderTexture::Backdrop)),
            _ => false,
        });
        let layer = TextureLayer {
            bounds: Some(world_rect),
            backdrop,
            composite: TextureComposite::Color {
                opacity: node.opacity,
                mode: ImageBlendMode::Normal,
            },
        };
        if let Some(drew) = with_layer(cx, layer, |cx| draw(cx, true, &mut paint_layer)) {
            return Some(drew);
        }
    }
    Some(draw(cx, false, &mut paint_layer))
}

fn paint_shader_fill(
    cx: &mut PaintCx<'_>,
    shader: &SceneShader,
    rect: Rect,
    zoom: f32,
    radii: (f32, Option<[f32; 4]>),
    mode: ImageBlendMode,
) {
    let (radius, corners) = radii;
    let textured = !shader.textures.is_empty();
    if textured {
        let clipped = corners.is_some() || radius > 0.0;
        if clipped {
            cx.backend.save();
            if let Some(corners) = corners {
                cx.backend.clip_round_rect_per_corner(rect, corners);
            } else {
                cx.backend.clip_round_rect(rect, radius);
            }
        }
        let painted = paint_shader(cx, shader, rect, zoom, TextureBlend::Color(mode));
        if clipped {
            cx.backend.restore();
        }
        if painted {
            return;
        }
    }
    let isolated = textured && mode != ImageBlendMode::Normal;
    if isolated {
        cx.backend.push_composite_layer(rect, 1.0, mode);
    }
    paint_shader_rect(cx, shader, rect, radius, corners);
    if isolated {
        cx.backend.restore();
    }
}

fn paint_rect_fill_layer(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    layer: &SceneFillLayer,
    world_rect: Rect,
    zoom: f32,
) {
    let radius = node.corner_radius * zoom;
    let radius = if radius > 0.5 { radius } else { 0.0 };
    let corner_radii = scaled_non_uniform_corner_radii(node, zoom);

    match layer {
        SceneFillLayer::Solid { color, .. } => {
            if let Some(radii) = corner_radii {
                cx.backend
                    .fill_round_rect_per_corner(world_rect, radii, *color);
            } else if radius > 0.0 {
                cx.backend.fill_round_rect(world_rect, radius, *color);
            } else {
                cx.backend.fill_rect(world_rect, *color);
            }
        }
        SceneFillLayer::Gradient { gradient, .. } => {
            paint_gradient_rect(cx, gradient, world_rect, radius, corner_radii);
        }
        SceneFillLayer::Shader { shader, blend_mode } => {
            paint_shader_fill(
                cx,
                shader,
                world_rect,
                zoom,
                (radius, corner_radii),
                *blend_mode,
            );
        }
        SceneFillLayer::Image { .. } => {
            paint_image_fill_layer(cx, node, layer, world_rect, zoom);
        }
    }
}

/// Paint one image layer without standalone-image placeholder art. Shape
/// callers use their existing clipping/degradation behavior around this AABB
/// paint while sharing the decode and compositing path with rectangles.
pub(super) fn paint_image_fill_layer(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    layer: &SceneFillLayer,
    world_rect: Rect,
    zoom: f32,
) -> bool {
    let SceneFillLayer::Image {
        src,
        src_id,
        fit,
        transform,
        original_size,
        tile_scale,
        adjustments,
        opacity,
        ..
    } = layer
    else {
        return false;
    };
    let mut image = SceneNode::leaf(node.id.as_str(), node.kind.clone());
    image.corner_radius = node.corner_radius;
    image.corner_radii = node.corner_radii;
    image.image_src = Some(Arc::clone(src));
    image.image_src_id = *src_id;
    image.image_fit = *fit;
    image.image_transform = *transform;
    image.image_original_size = *original_size;
    image.image_tile_scale = *tile_scale;
    image.image_adjustments = *adjustments;
    image.image_blend_mode = ImageBlendMode::Normal;
    image.opacity = *opacity;
    // A CSS/background fill miss is transparent. It still queues its decode,
    // but standalone image placeholder art must not cover lower layers.
    paint_image_node(cx, &image, world_rect, zoom, src, false);
    true
}

/// Paint a non-solid layer across its destination AABB. Callers install an
/// exact silhouette clip first, which turns the existing rectangle gradient,
/// shader, and image backends into faithful shape fills without duplicating
/// those rich paint implementations.
pub(super) fn paint_clipped_shape_rich_fill_layer(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    layer: &SceneFillLayer,
    world_rect: Rect,
    zoom: f32,
) -> bool {
    match layer {
        SceneFillLayer::Solid { .. } => false,
        SceneFillLayer::Gradient { gradient, .. } => {
            paint_gradient_rect(cx, gradient, world_rect, 0.0, None);
            true
        }
        SceneFillLayer::Shader { shader, blend_mode } => {
            paint_shader_fill(cx, shader, world_rect, zoom, (0.0, None), *blend_mode);
            true
        }
        SceneFillLayer::Image { .. } => {
            paint_image_fill_layer(cx, node, layer, world_rect, zoom);
            true
        }
    }
}

/// Solid fallback used by shapes whose backend has no gradient/shader
/// primitive for that geometry. This matches the loader's legacy projection,
/// but does it per layer so the complete stack is retained.
pub(super) fn fill_layer_fallback_color(layer: &SceneFillLayer) -> Option<crate::Color> {
    let fold_opacity = |color: crate::Color, opacity: f32| crate::Color {
        a: color.a * opacity.clamp(0.0, 1.0),
        ..color
    };
    match layer {
        SceneFillLayer::Solid { color, .. } => Some(*color),
        SceneFillLayer::Gradient { gradient, .. } => match gradient {
            SceneGradient::Linear { opacity, stops, .. }
            | SceneGradient::BoxLinear { opacity, stops, .. }
            | SceneGradient::BoxRadial { opacity, stops, .. }
            | SceneGradient::Radial { opacity, stops, .. } => {
                stops.first().map(|stop| fold_opacity(stop.color, *opacity))
            }
            SceneGradient::Mesh {
                colors, opacity, ..
            } => colors
                .first()
                .copied()
                .map(|color| fold_opacity(color, *opacity)),
        },
        SceneFillLayer::Shader { shader, .. } => {
            Some(fold_opacity(shader.fallback, shader.opacity))
        }
        SceneFillLayer::Image { .. } => None,
    }
}

/// Paint an SVG path's complete canonical fill stack. One exact path clip
/// shapes every AABB layer, preserving the silhouette without applying edge AA
/// twice; shaders keep their documented fallback on unsupported backends.
pub(super) fn paint_svg_path_fill_layers(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    world_rect: Rect,
    zoom: f32,
    d: &str,
) -> bool {
    paint_clipped_fill_layers_with(
        cx,
        node,
        world_rect,
        zoom,
        |backend| backend.clip_svg_path_in_rect(d, world_rect, node.even_odd_fill),
        |cx, layer| match layer {
            SceneFillLayer::Solid { color, .. } => {
                // The path clip owns the only anti-aliased silhouette edge.
                // Re-drawing the same path here would square edge coverage.
                cx.backend.fill_rect(world_rect, *color);
            }
            SceneFillLayer::Gradient { gradient, .. } => {
                // Gradient coordinates are defined by `world_rect` on both
                // path backends. Paint the AABB and let the exact clip shape it
                // so linear/radial paths do not receive AA twice.
                paint_gradient_rect(cx, gradient, world_rect, 0.0, None);
            }
            SceneFillLayer::Shader { shader, blend_mode } => {
                paint_shader_fill(cx, shader, world_rect, zoom, (0.0, None), *blend_mode);
            }
            SceneFillLayer::Image { .. } => {
                paint_image_fill_layer(cx, node, layer, world_rect, zoom);
            }
        },
    )
}

pub(super) fn paint_svg_path_gradient(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    gradient: &SceneGradient,
    world_rect: Rect,
    d: &str,
    mesh_fallback: Option<crate::Color>,
) {
    match gradient {
        SceneGradient::BoxLinear { .. } | SceneGradient::BoxRadial { .. } => {
            cx.backend.save();
            cx.backend
                .clip_svg_path_in_rect(d, world_rect, node.even_odd_fill);
            paint_gradient_rect(cx, gradient, world_rect, 0.0, None);
            cx.backend.restore();
        }
        SceneGradient::Linear {
            angle_deg,
            opacity,
            stops,
        } => {
            let flat: Vec<(f32, crate::Color)> =
                stops.iter().map(|s| (s.offset, s.color)).collect();
            cx.backend
                .fill_svg_path_in_rect_linear_gradient_with_fill_rule(
                    d,
                    world_rect,
                    &flat,
                    *angle_deg,
                    *opacity,
                    node.even_odd_fill,
                );
        }
        SceneGradient::Radial {
            cx: gx,
            cy,
            radius,
            opacity,
            stops,
        } => {
            let flat: Vec<(f32, crate::Color)> =
                stops.iter().map(|s| (s.offset, s.color)).collect();
            cx.backend
                .fill_svg_path_in_rect_radial_gradient_with_fill_rule(
                    d,
                    world_rect,
                    &flat,
                    *gx,
                    *cy,
                    *radius,
                    *opacity,
                    node.even_odd_fill,
                );
        }
        // There is no per-vertex SVG-path mesh primitive. Preserve the
        // documented first-vertex fallback for this individual layer.
        SceneGradient::Mesh {
            colors, opacity, ..
        } => {
            let first_vertex = colors.first().copied().map(|color| crate::Color {
                a: color.a * opacity.clamp(0.0, 1.0),
                ..color
            });
            if let Some(color) = mesh_fallback.or(first_vertex) {
                cx.backend.fill_svg_path_in_rect_with_fill_rule(
                    d,
                    world_rect,
                    color,
                    node.even_odd_fill,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_scene::{
        GeneratedShaderInput, NodeKind, SceneGeneratedShaderTexture, SceneShaderTexture,
        SceneStroke, SceneStrokeAlign,
    };
    use crate::{Color, Point2D, RenderBackend, TextLayout};

    #[derive(Debug, PartialEq)]
    enum Op {
        Composite(Rect, f32, ImageBlendMode),
        Fill(u8),
        TextureAttempt,
        RawShader,
        Stroke,
        Restore,
    }

    #[derive(Default)]
    struct CaptureBackend {
        ops: Vec<Op>,
    }

    impl RenderBackend for CaptureBackend {
        fn begin_frame(&mut self) {}
        fn end_frame(&mut self) {}
        fn fill_rect(&mut self, _: Rect, color: Color) {
            self.ops.push(Op::Fill((color.r * 255.0).round() as u8));
        }
        fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {
            self.ops.push(Op::Stroke);
        }
        fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
        fn with_texture_layer(
            &mut self,
            _: TextureLayer,
            _: &mut dyn FnMut(&mut dyn RenderBackend),
        ) -> bool {
            self.ops.push(Op::TextureAttempt);
            false
        }
        fn fill_round_rect_shader(
            &mut self,
            _: Rect,
            _: f32,
            _: &str,
            _: &[(&str, &[f32])],
            _: f32,
            _: Color,
        ) {
            self.ops.push(Op::RawShader);
        }
        fn clip_rect(&mut self, _: Rect) {}
        fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {
            self.ops.push(Op::Stroke);
        }
        fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
        fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {
            self.ops.push(Op::Stroke);
        }
        fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
        fn save(&mut self) {}
        fn push_composite_layer(&mut self, bounds: Rect, opacity: f32, mode: ImageBlendMode) {
            self.ops.push(Op::Composite(bounds, opacity, mode));
        }
        fn restore(&mut self) {
            self.ops.push(Op::Restore);
        }
        fn translate(&mut self, _: Point2D) {}
        fn resize(&mut self, _: u32, _: u32) {}
        fn dpi_scale(&self) -> f32 {
            1.0
        }
    }

    fn solid(red: u8, blend_mode: ImageBlendMode) -> SceneFillLayer {
        SceneFillLayer::Solid {
            color: Color {
                r: f32::from(red) / 255.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            blend_mode,
        }
    }

    #[test]
    fn canonical_front_to_back_layers_paint_back_to_front_with_blends() {
        let mut node = SceneNode::leaf("layered", NodeKind::Rect);
        node.opacity = 0.5;
        node.stroke = Some(SceneStroke {
            color: Color::BLACK,
            width: 1.0,
            sides: None,
            align: SceneStrokeAlign::Center,
        });
        node.fill_layers = vec![
            solid(3, ImageBlendMode::Screen),
            solid(2, ImageBlendMode::Normal),
            solid(1, ImageBlendMode::Multiply),
        ];
        let mut backend = CaptureBackend::default();
        let bounds = Rect::xywh(0.0, 0.0, 20.0, 20.0);
        assert!(paint_fill_layers_then_stroke(
            &mut PaintCx {
                backend: &mut backend,
            },
            &node,
            bounds,
            1.0,
        ));
        assert_eq!(
            backend.ops,
            vec![
                Op::Composite(bounds, 0.5, ImageBlendMode::Normal),
                Op::Composite(bounds, 1.0, ImageBlendMode::Multiply),
                Op::Fill(1),
                Op::Restore,
                Op::Fill(2),
                Op::Composite(bounds, 1.0, ImageBlendMode::Screen),
                Op::Fill(3),
                Op::Restore,
                Op::Restore,
                Op::Stroke,
            ]
        );
    }

    #[test]
    fn unavailable_background_image_is_transparent_over_lower_fill() {
        let mut node = SceneNode::leaf("layered-image", NodeKind::Rect);
        node.fill_layers = vec![
            SceneFillLayer::Image {
                src: Arc::from("placeholder://missing-background"),
                src_id: 42,
                fit: Default::default(),
                transform: None,
                original_size: None,
                tile_scale: 1.0,
                adjustments: Default::default(),
                opacity: 1.0,
                blend_mode: ImageBlendMode::Normal,
            },
            solid(7, ImageBlendMode::Normal),
        ];
        let mut backend = CaptureBackend::default();

        assert!(paint_fill_layers_then_stroke(
            &mut PaintCx {
                backend: &mut backend,
            },
            &node,
            Rect::xywh(0.0, 0.0, 20.0, 20.0),
            1.0,
        ));

        assert_eq!(backend.ops, vec![Op::Fill(7)]);
    }

    #[test]
    fn unbound_geometry_stage_keeps_lower_paint_without_a_color_capture() {
        let mut node = SceneNode::leaf("automatic-fill", NodeKind::Rect);
        let bounds = Rect::xywh(30.0, 40.0, 20.0, 20.0);
        node.bounds = bounds;
        for mixed in [false, true] {
            let shader = SceneShader {
                sksl: "half4 main(float2 p) { return half4(1, 0, 1, 1); }".into(),
                sample_time: None,
                uniforms: Vec::new(),
                textures: mixed
                    .then(|| SceneShaderTexture {
                        name: "backdrop".into(),
                        input: ShaderTexture::Backdrop,
                        image_id: 0,
                    })
                    .into_iter()
                    .collect(),
                generated_textures: vec![SceneGeneratedShaderTexture {
                    position: 0,
                    name: "field".into(),
                    input: GeneratedShaderInput::GeometrySdf,
                }],
                opacity: 1.0,
                fallback: Color::RED,
            };
            node.fill_layers = vec![
                SceneFillLayer::Shader {
                    shader: shader.clone(),
                    blend_mode: ImageBlendMode::Multiply,
                },
                solid(17, ImageBlendMode::Normal),
            ];
            let mut backend = CaptureBackend::default();
            let mut cx = PaintCx {
                backend: &mut backend,
            };
            assert!(paint_fill_layers(&mut cx, &node, bounds, 1.0));
            // The legacy mirrored shader cannot run childless either.
            paint_shader_rect(&mut cx, &shader, bounds, 0.0, None);
            assert_eq!(backend.ops, [Op::Fill(17)]);

            node.fill_layers.pop();
            let mut backend = CaptureBackend::default();
            assert!(paint_fill_layers(
                &mut PaintCx {
                    backend: &mut backend
                },
                &node,
                bounds,
                1.0
            ));
            assert!(
                backend.ops.is_empty(),
                "a generated-only stack must not fall through"
            );
        }
    }
}
