//! Figma sibling masks for the shared canvas painter.
//!
//! A mask run assembles front siblings, then applies its independent mask
//! source with DstIn (plus luma conversion for LUMINANCE). Never apply
//! DstIn to the page itself. A backdrop reader in the run needs a sampleable
//! surface, even when the same mask could otherwise use a geometry clip.

use super::{
    flatten_path_points, node_world_rect, paint_node_inner, sibling_mask_layer_bounds, vector_mask,
    world_path_points, NodeKind, OverlayTransform, PaintCx, PaintNodeHits, PaintNodeOptions,
    Point2D, Rect, SceneNode,
};
use crate::layout_scene::{MaskType, SceneFillLayer};
use crate::render_backend::{TextureComposite, TextureLayer};
use crate::widgets::texture_paint::with_layer;
use crate::ImageBlendMode;

enum ActiveMask<'a> {
    Clip,
    Pixel { node: &'a SceneNode, kind: MaskType },
}

pub(super) fn mask_type(node: &SceneNode) -> Option<MaskType> {
    node.mask_type
        .or_else(|| node.is_mask.then_some(MaskType::Alpha))
}

/// Paint a container's topmost-first child list back-to-front while honoring
/// sibling-mask runs. A new mask finishes the preceding run before it starts a
/// fresh one, so two masks never accidentally nest their DstIn operations.
pub(super) fn paint_child_siblings<'a>(
    cx: &mut PaintCx<'_>,
    children: &'a [SceneNode],
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    parent_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
) {
    let mut active = None;
    let mut index = children.len();
    while index > 0 {
        index -= 1;
        let child = &children[index];
        let Some(kind) = mask_type(child) else {
            let child_hits = paint_node_inner(cx, child, options, transforms, parent_hovered);
            hits.merge_missing(child_hits);
            continue;
        };

        finish_active_mask(cx, active.take(), options, transforms);
        let hidden = child.hidden || options.hidden == Some(child.id.as_str());
        if !hidden {
            if options.clean_scene {
                let start = children[..index]
                    .iter()
                    .rposition(|node| mask_type(node).is_some())
                    .map_or(0, |i| i + 1);
                let run = &children[start..index];
                if ((kind != MaskType::Vector && child.needs_shader_backdrop)
                    || run.iter().any(|node| node.needs_shader_backdrop))
                    && paint_sampleable_mask(
                        cx,
                        child,
                        kind,
                        run,
                        options,
                        transforms,
                        parent_hovered,
                        hits,
                    )
                {
                    hits.merge_missing(PaintNodeHits::for_node(
                        child,
                        options,
                        transforms,
                        parent_hovered,
                    ));
                    index = start;
                    continue;
                }
            }
            active = begin_mask(cx, child, kind, &children[..index], options, transforms);
            hits.merge_missing(PaintNodeHits::for_node(
                child,
                options,
                transforms,
                parent_hovered,
            ));
        }
    }
    finish_active_mask(cx, active, options, transforms);
}

/// When the run contains a backdrop shader, ordinary saveLayers are opaque
/// to surface snapshots. Use explicit surfaces for precisely this mask run.
#[allow(clippy::too_many_arguments)]
fn paint_sampleable_mask<'a>(
    cx: &mut PaintCx<'_>,
    mask: &'a SceneNode,
    kind: MaskType,
    front: &'a [SceneNode],
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    parent_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
) -> bool {
    let bounds = sibling_mask_layer_bounds(
        mask,
        front.iter(),
        options.viewport_origin,
        options.zoom,
        options.cull,
        options.hidden,
        transforms,
    );
    let layer = TextureLayer {
        bounds: Some(bounds),
        backdrop: false,
        composite: TextureComposite::Color {
            opacity: 1.0,
            mode: ImageBlendMode::Normal,
        },
    };
    with_layer(cx, layer, |cx| {
        // The compatible surface has only the device scissor bounds. Replay
        // actual child clips before a shader samples preceding siblings,
        // otherwise hidden geometry can be reflected back into visible pixels.
        for clip in options.child_clips.borrow().iter() {
            clip.replay(cx, transforms);
        }
        paint_child_siblings(cx, front, options, transforms, parent_hovered, hits);
        let layer = TextureLayer {
            bounds: None,
            backdrop: false,
            composite: TextureComposite::Mask {
                luminance: kind == MaskType::Luminance,
            },
        };
        if with_layer(cx, layer, |cx| {
            paint_mask_source(cx, mask, kind, options, transforms)
        })
        .is_none()
        {
            cx.backend
                .push_mask_source_layer(kind == MaskType::Luminance);
            paint_mask_source(cx, mask, kind, options, transforms);
            cx.backend.restore();
        }
    })
    .is_some()
}

fn begin_mask<'a>(
    cx: &mut PaintCx<'_>,
    mask: &'a SceneNode,
    kind: MaskType,
    front_siblings: &'a [SceneNode],
    options: &PaintNodeOptions<'_, '_>,
    transforms: &[OverlayTransform],
) -> Option<ActiveMask<'a>> {
    if kind == MaskType::Alpha
        && alpha_clip_is_exact(mask)
        && push_alpha_path_clip(cx, mask, options)
    {
        return Some(ActiveMask::Clip);
    }

    if !cx.backend.supports_pixel_masks() {
        if kind == MaskType::Vector {
            cx.backend.save();
            cx.backend.clip_rect(Rect::ZERO);
            return Some(ActiveMask::Clip);
        }
        return None;
    }

    // Only the siblings between this mask and the next mask toward the front
    // belong to this run. Include both their effect-aware subtrees and the
    // complete mask source, then cap the allocation at the visible cull.
    let content = front_siblings
        .iter()
        .rev()
        .take_while(|node| mask_type(node).is_none());
    let bounds = sibling_mask_layer_bounds(
        mask,
        content,
        options.viewport_origin,
        options.zoom,
        options.cull,
        options.hidden,
        transforms,
    );
    cx.backend
        .push_composite_layer(bounds, 1.0, ImageBlendMode::Normal);
    Some(ActiveMask::Pixel { node: mask, kind })
}

fn finish_active_mask(
    cx: &mut PaintCx<'_>,
    active: Option<ActiveMask<'_>>,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
) {
    match active {
        None => {}
        Some(ActiveMask::Clip) => cx.backend.restore(),
        Some(ActiveMask::Pixel { node, kind }) => {
            cx.backend
                .push_mask_source_layer(kind == MaskType::Luminance);
            paint_mask_source(cx, node, kind, options, transforms);
            // First restore applies the assembled source to isolated content
            // with DstIn; second restore composites the result over backdrop.
            cx.backend.restore();
            cx.backend.restore();
        }
    }
}

fn paint_mask_source(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    kind: MaskType,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
) {
    if kind == MaskType::Vector {
        cx.backend.save();
        apply_mask_transform(cx, node, options, false);
        vector_mask::paint_coverage(cx, node, options.viewport_origin, options.zoom);
        cx.backend.restore();
        return;
    }
    let mask_options = PaintNodeOptions {
        details: options.details,
        viewport_origin: options.viewport_origin,
        zoom: options.zoom,
        edit_caret: None,
        cull: options.cull,
        reveals: None,
        hovered: None,
        selected: None,
        pen: None,
        hidden: options.hidden,
        now_ms: options.now_ms,
        generating_descendant_ids: None,
        generation_accent: None,
        queued_shell_ids: None,
        mask_source: true,
        show_video_badge: options.show_video_badge,
        suppress_node_composite_id: Some(node.id.as_str()),
        // Mask coverage must stay exact even mid-gesture — a
        // skipped sub-pixel mask leaf would change what the
        // mask reveals, not just its fidelity.
        fast_interaction: false,
        clean_scene: options.clean_scene,
        detached_effect_source: options.detached_effect_source,
        child_clips: options.child_clips,
    };
    let _ = paint_node_inner(cx, node, &mask_options, transforms, false);
}

fn alpha_clip_is_exact(mask: &SceneNode) -> bool {
    if mask.kind != NodeKind::Path
        || mask.opacity != 1.0
        || mask.composite_opacity != 1.0
        || mask.stroke.is_some()
        || !mask.effects.is_empty()
        || !mask.effect_stack.is_empty()
        || mask.uses_shader_textures
        || !mask.children.is_empty()
    {
        return false;
    }
    if mask.fill_layers.is_empty() {
        return mask.gradient.is_none()
            && mask.shader.is_none()
            && mask.image_src.is_none()
            && mask.fill.is_some_and(|color| color.a == 1.0);
    }
    mask.fill_layers
        .iter()
        .all(|layer| layer.blend_mode() == ImageBlendMode::Normal)
        && mask
            .fill_layers
            .iter()
            .any(|layer| matches!(layer, SceneFillLayer::Solid { color, .. } if color.a == 1.0))
}

/// Install a path mask in device space while restoring the canvas
/// transform to the parent before masked siblings paint. Skia/CanvasKit clips
/// are captured in device coordinates, so applying the mask's own flip /
/// rotation, clipping, then applying the inverse keeps the clip transformed
/// without transforming the sibling content.
fn push_alpha_path_clip(
    cx: &mut PaintCx<'_>,
    mask: &SceneNode,
    options: &PaintNodeOptions<'_, '_>,
) -> bool {
    if mask.hidden
        || mask.kind != NodeKind::Path
        || mask.bounds.size.x <= 0.0
        || mask.bounds.size.y <= 0.0
    {
        return false;
    }

    let viewport_origin = options.viewport_origin;
    let zoom = options.zoom;
    let world_rect = node_world_rect(mask, viewport_origin, zoom);
    let svg_path = mask
        .svg_path
        .as_deref()
        .filter(|path| !path.trim().is_empty());
    let flattened = svg_path.is_none().then(|| flatten_path_points(mask));
    let polygon = flattened
        .as_ref()
        .filter(|_| mask.path_closed)
        .map(|points| world_path_points(points.as_slice(), viewport_origin, zoom))
        .filter(|points| points.as_slice().len() >= 3);
    if svg_path.is_none() && polygon.is_none() {
        return false;
    }

    cx.backend.save();
    apply_mask_transform(cx, mask, options, false);
    if let Some(path) = svg_path {
        cx.backend
            .clip_svg_path_in_rect(path, world_rect, mask.even_odd_fill);
    } else if let Some(points) = polygon.as_ref() {
        cx.backend.clip_polygon(points.as_slice());
    }
    // Return to the parent's transform while retaining the device-space clip.
    apply_mask_transform(cx, mask, options, true);
    true
}

fn apply_mask_transform(
    cx: &mut PaintCx<'_>,
    mask: &SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    inverse: bool,
) {
    if !mask.flip_x && !mask.flip_y && mask.rotation.abs() <= f32::EPSILON {
        return;
    }
    let viewport_origin = options.viewport_origin;
    let zoom = options.zoom;
    let pivot_doc = mask.aggregate_bounds();
    let pivot = Point2D::new(
        viewport_origin.x + (pivot_doc.origin.x + pivot_doc.size.x / 2.0) * zoom,
        viewport_origin.y + (pivot_doc.origin.y + pivot_doc.size.y / 2.0) * zoom,
    );
    OverlayTransform {
        pivot,
        rotation: mask.rotation,
        flip_x: mask.flip_x,
        flip_y: mask.flip_y,
    }
    .apply(cx, inverse);
}
