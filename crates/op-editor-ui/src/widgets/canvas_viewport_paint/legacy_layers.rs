//! Legacy ordinary effects for documents without shader stages.

use super::*;
use crate::render_backend::{TextureComposite, TextureFilter, TextureLayer};
use crate::widgets::texture_paint::with_layer;

pub(super) fn paint_legacy_layers<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    is_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
) {
    let zoom = options.zoom;
    let world_rect = node_world_rect(node, options.viewport_origin, zoom);
    let dpi_scale = cx.backend.dpi_scale();
    // Background blur filters content already painted behind this
    // node, clipped to the node silhouette. Keep the backdrop layer
    // open while the node paints so translucent fills and children
    // composite over the filtered copy.
    let background_blur_sigma = node
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::BackgroundBlur { radius } if *radius > 0.0 => Some(*radius * 0.5 * zoom),
            _ => None,
        })
        // Sub-pixel backdrop blur is invisible; skip its save-layer.
        // Gestures skip all backdrop layers (interactive degrade).
        .filter(|sigma| {
            !options.fast_interaction && sigma * dpi_scale >= MIN_VISIBLE_EFFECT_DEVICE_PX
        });
    let background_blur_pushed = if let Some(sigma) =
        background_blur_sigma.filter(|_| world_rect.size.x > 0.0 && world_rect.size.y > 0.0)
    {
        cx.backend.save();
        let radius = if node.kind == NodeKind::Ellipse {
            world_rect.size.x.min(world_rect.size.y) / 2.0
        } else {
            node.corner_radius * zoom
        };
        if let Some(radii) = scaled_non_uniform_corner_radii(node, zoom) {
            cx.backend.clip_round_rect_per_corner(world_rect, radii);
        } else if radius > 0.5 {
            cx.backend.clip_round_rect(world_rect, radius);
        } else {
            cx.backend.clip_rect(world_rect);
        }
        cx.backend.push_backdrop_blur_layer(sigma);
        true
    } else {
        false
    };

    // Apply local group opacity and node-level blend together after the node's
    // own paint and descendants have assembled. Mask roots suppress authored
    // blend against the mask-source layer, but still need a Normal layer when
    // local group opacity must be applied once.
    let (opacity, mode) = node_layers::node_composite(node, options);
    let node_composite_pushed = mode != crate::ImageBlendMode::Normal || opacity < 1.0;
    let composite_bounds = |transforms: &[OverlayTransform]| {
        node_composite_layer_bounds(
            node,
            options.viewport_origin,
            options.zoom,
            options.cull,
            options.hidden,
            transforms,
        )
    };

    // Gaussian layer blur (Figma "Layer blur"): capture the node's
    // whole rendered output — shadows, fill, stroke, children — into
    // an offscreen layer and blur it on the matching `restore`. The
    // CSS radius → Skia sigma conversion is `radius / 2`, scaled by
    // the viewport zoom. Popped at every return path below alongside
    // the transform save.
    let blur_sigma = node
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::Blur(b) if b.radius > 0.0 => Some(b.radius * 0.5 * zoom),
            _ => None,
        })
        // Sub-pixel layer blur is invisible; skip its save-layer.
        // Gestures skip all blur layers (interactive degrade).
        .filter(|sigma| {
            !options.fast_interaction && sigma * dpi_scale >= MIN_VISIBLE_EFFECT_DEVICE_PX
        });
    // Only replace an ordinary saveLayer when its descendants ask to
    // sample it. A surface snapshot cannot see an outstanding saveLayer.
    if node.needs_shader_backdrop
        && (node_composite_pushed || blur_sigma.is_some() || background_blur_pushed)
    {
        let bounds = composite_bounds(transforms);
        let layer = TextureLayer {
            bounds: Some(bounds),
            backdrop: false,
            composite: TextureComposite::Color { opacity, mode },
        };
        if with_layer(cx, layer, |cx| {
            paint_legacy_content(cx, node, options, transforms, is_hovered, hits);
            if let Some(sigma) = blur_sigma {
                cx.backend
                    .apply_texture_filter(bounds, TextureFilter::Blur { sigma });
            }
        })
        .is_some()
        {
            if background_blur_pushed {
                cx.backend.restore();
                cx.backend.restore();
            }
            return;
        }
    }
    if node_composite_pushed {
        cx.backend
            .push_composite_layer(composite_bounds(transforms), opacity, mode);
    }
    if let Some(sigma) = blur_sigma {
        cx.backend.push_blur_layer(sigma);
    }
    paint_legacy_content(cx, node, options, transforms, is_hovered, hits);
    if blur_sigma.is_some() {
        cx.backend.restore();
    }
    if node_composite_pushed {
        cx.backend.restore();
    }
    if background_blur_pushed {
        cx.backend.restore();
        cx.backend.restore();
    }
}

fn paint_legacy_content<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    is_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
) {
    let world_rect = node_world_rect(node, options.viewport_origin, options.zoom);
    let zoom = options.zoom;
    let dpi_scale = cx.backend.dpi_scale();
    // Drop shadows paint behind the node's own fill. Only kinds
    // whose silhouette a rounded rect / ellipse can represent
    // faithfully (Frame / Rect / Ellipse) cast one; Polygon / Line
    // / Path shadows are deferred until a shape-mask path exists.
    if !node.effects.is_empty()
        && !options.fast_interaction
        && world_rect.size.x > 0.0
        && world_rect.size.y > 0.0
        && matches!(
            node.kind,
            NodeKind::Frame | NodeKind::Rect | NodeKind::Ellipse
        )
    {
        paint_drop_shadows(cx, node, world_rect, zoom, dpi_scale);
    }

    super::content::paint_contents(cx, node, options, transforms, is_hovered, hits, false);
}
