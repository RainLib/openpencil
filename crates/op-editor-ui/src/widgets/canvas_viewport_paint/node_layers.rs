//! Shared ordered execution and all subtree capture decisions.

use std::cell::OnceCell;

use super::*;
use crate::layout_scene::SceneEffectStage;
use crate::render_backend::{TextureBlend, TextureComposite, TextureFilter, TextureLayer};
use crate::widgets::texture_paint::{paint_shader, prepare_images, with_layer};
use inner_shadow::Silhouette;

pub(super) fn node_composite(
    node: &SceneNode,
    options: &PaintNodeOptions<'_, '_>,
) -> (f32, crate::ImageBlendMode) {
    let mode = if options.suppress_node_composite_id == Some(node.id.as_str()) {
        crate::ImageBlendMode::Normal
    } else {
        node.blend_mode
    };
    let opacity = if node.composite_opacity.is_finite() {
        node.composite_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let opacity = options
        .reveals
        .and_then(|schedule| schedule.external.map(|writes| (writes, schedule.now_ms)))
        .map_or(opacity, |(writes, now_ms)| {
            opacity * writes.content_opacity(&node.id, now_ms)
        });
    (opacity, mode)
}

pub(super) fn paint_node_layers<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    is_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
) {
    if !node.effect_stack.is_empty() {
        if super::pen_effect_dispatch::paint(cx, node, options, transforms, is_hovered, hits) {
            return;
        }
        if let Some(bounds) = layer_bounds::ordered_node_bounds(
            node,
            options.viewport_origin,
            options.zoom,
            options.hidden,
        ) {
            for stage in &node.effect_stack {
                if let Some(shader) = stage.shader() {
                    prepare_images(cx, shader, bounds);
                }
            }
            let (opacity, mode) = node_composite(node, options);
            let layer = TextureLayer {
                bounds: Some(bounds),
                backdrop: node
                    .effect_stack
                    .iter()
                    .any(SceneEffectStage::reads_backdrop),
                composite: TextureComposite::Color { opacity, mode },
            };
            if with_layer(cx, layer, |cx| {
                content::paint_contents(cx, node, options, transforms, is_hovered, hits, true);
                // Unlike the ordinary fill/inset/stroke path, ordered
                // stages receive the complete node output. Keep the inset
                // at its authored position relative to shader stages.
                let inset = OnceCell::new();
                for stage in &node.effect_stack {
                    apply_stage(cx, node, stage, bounds, options, &inset);
                }
            })
            .is_some()
            {
                return;
            }
        }
    }
    legacy_layers::paint_legacy_layers(cx, node, options, transforms, is_hovered, hits);
}

fn apply_stage<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    stage: &SceneEffectStage,
    bounds: Rect,
    options: &PaintNodeOptions<'_, '_>,
    inset: &OnceCell<Option<Silhouette<'a>>>,
) {
    // A blended outer shadow needs the parent sampler but must paint
    // outside the shape. Coverage-preserving shaders already carry a mask.
    let clip = match stage {
        SceneEffectStage::Ordinary(Effect::BackgroundBlur { .. }) => true,
        SceneEffectStage::Shader(shader) | SceneEffectStage::PenShader(shader) => {
            stage.reads_backdrop() && !op_pen_loader::shader_preserves_effect_coverage(shader)
        }
        _ => false,
    };
    if clip {
        cx.backend.save();
        clip_node_shape(cx, node, options);
    }
    let zoom = options.zoom;
    match stage {
        SceneEffectStage::Shader(shader) | SceneEffectStage::PenShader(shader) => {
            // If a child is absent or compilation fails, leave the prior
            // pixels unchanged, then continue with the next enabled stage.
            paint_shader(cx, shader, bounds, zoom, TextureBlend::Replace);
        }
        SceneEffectStage::Ordinary(Effect::Blur(blur)) => {
            cx.backend.apply_texture_filter(
                bounds,
                TextureFilter::Blur {
                    sigma: blur.radius * 0.5 * zoom,
                },
            );
        }
        SceneEffectStage::Ordinary(Effect::BackgroundBlur { radius }) => {
            cx.backend.apply_texture_filter(
                bounds,
                TextureFilter::BackdropBlur {
                    sigma: radius * 0.5 * zoom,
                },
            );
        }
        SceneEffectStage::Ordinary(Effect::DropShadow(shadow)) if !shadow.inner => {
            cx.backend.apply_texture_filter(
                bounds,
                TextureFilter::Shadow {
                    dx: shadow.offset_x * zoom,
                    dy: shadow.offset_y * zoom,
                    sigma: shadow.blur.max(0.0) * 0.5 * zoom,
                    color: shadow.color,
                    blend_mode: shadow_blend::paint_mode(shadow.blend_mode),
                },
            );
        }
        SceneEffectStage::Ordinary(Effect::DropShadow(shadow)) => {
            inner_shadow::paint_ordered(cx, node, options, shadow, inset);
        }
    }
    if clip {
        cx.backend.restore();
    }
}

pub(super) fn clip_node_shape(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    options: &PaintNodeOptions<'_, '_>,
) {
    let rect = node_world_rect(node, options.viewport_origin, options.zoom);
    match node.kind {
        NodeKind::Ellipse => {
            let inner = node.arc_inner_radius.unwrap_or(0.0).clamp(0.0, 1.0);
            let sweep = node.arc_sweep_angle.unwrap_or(360.0);
            if inner > 0.0 || sweep.abs() < 359.9 {
                let path =
                    shapes::arc_polygon(rect, node.arc_start_angle.unwrap_or(0.0), sweep, inner);
                cx.backend.clip_polygon(&path);
            } else {
                cx.backend.clip_oval(rect);
            }
        }
        NodeKind::Polygon => cx
            .backend
            .clip_polygon(&regular_polygon_points(rect, node.polygon_sides)),
        NodeKind::Path if node.svg_path.is_some() => {
            cx.backend.clip_svg_path_in_rect(
                node.svg_path.as_deref().unwrap(),
                rect,
                node.even_odd_fill,
            );
        }
        NodeKind::Path if node.path_closed => {
            let points = flatten_path_points(node);
            let world = world_path_points(points.as_slice(), options.viewport_origin, options.zoom);
            cx.backend.clip_polygon(world.as_slice());
        }
        NodeKind::Group if rect.size.x <= 0.0 || rect.size.y <= 0.0 => {
            if let Some(bounds) = layer_bounds::ordered_node_bounds(
                node,
                options.viewport_origin,
                options.zoom,
                options.hidden,
            ) {
                cx.backend.clip_rect(bounds);
            } else {
                cx.backend.clip_rect(Rect::xywh(0.0, 0.0, 0.0, 0.0));
            }
        }
        _ => {
            if let Some(radii) = scaled_non_uniform_corner_radii(node, options.zoom) {
                cx.backend.clip_round_rect_per_corner(rect, radii);
            } else if node.corner_radius > 0.0 {
                cx.backend
                    .clip_round_rect(rect, node.corner_radius * options.zoom);
            } else {
                cx.backend.clip_rect(rect);
            }
        }
    }
}
