//! Visual envelope for Pen bindings, which does not depend on the binding cut.

use super::{
    apply_node_transform, finite_normalized_rect, intersect_rects, outset_rect,
    stroke_visual_bounds, translate_rect, union_options, BoundsResult, FILTER_OUTSET_PER_RADIUS,
};
use crate::layout_scene::{Effect, SceneEffectStage, SceneNode};
use crate::Rect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PenBlurSigmas {
    pub layer: f32,
    pub backdrop: f32,
}

fn ordinary_effects(node: &SceneNode) -> impl Iterator<Item = Effect> + '_ {
    node.effects
        .iter()
        .copied()
        .filter(|_| node.effect_stack.is_empty())
        .chain(node.effect_stack.iter().filter_map(|stage| match stage {
            SceneEffectStage::Ordinary(effect) => Some(*effect),
            _ => None,
        }))
}

/// Pen accumulates the variance of all enabled layer blurs and backdrop
/// blurs separately. It does not expand the crop by the sum of their radii.
pub(crate) fn blur_sigmas(node: &SceneNode) -> Option<PenBlurSigmas> {
    let mut layer = 0.0_f64;
    let mut backdrop = 0.0_f64;
    for effect in ordinary_effects(node) {
        let (sum, radius) = match effect {
            Effect::Blur(blur) => (&mut layer, blur.radius),
            Effect::BackgroundBlur { radius } => (&mut backdrop, radius),
            Effect::DropShadow(_) => continue,
        };
        if !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let sigma = f64::from(radius) * 0.5;
        *sum += sigma * sigma;
    }
    let layer = layer.sqrt() as f32;
    let backdrop = backdrop.sqrt() as f32;
    (layer.is_finite() && backdrop.is_finite()).then_some(PenBlurSigmas { layer, backdrop })
}

/// Returns doc-space bounds with the receiving root transform omitted. The
/// final canvas applies that transform. Descendants keep their own mirrors,
/// rotations, visibility and clipping within the detached crop.
pub(crate) fn visual_bounds(node: &SceneNode, hidden: Option<&str>) -> Option<Rect> {
    subtree_visual_bounds(node, false, hidden).ok()?
}

fn subtree_visual_bounds(
    node: &SceneNode,
    include_transform: bool,
    hidden: Option<&str>,
) -> BoundsResult {
    if node.hidden || hidden == Some(node.id.as_str()) {
        return Ok(None);
    }

    let own_bounds = finite_normalized_rect(node.bounds)?;
    let silhouette = own_bounds
        .map(|rect| stroke_visual_bounds(node, rect))
        .transpose()?;
    let mut visual = silhouette;
    for child in node.visible_children() {
        let mut bounds = subtree_visual_bounds(child, true, hidden)?;
        if node.clip_content {
            bounds = bounds
                .zip(own_bounds)
                .and_then(|(child, clip)| intersect_rects(child, clip));
        }
        visual = union_options(visual, bounds)?;
    }

    // Every shadow expands the same own silhouette. It must not cast from
    // earlier shadows or an unrelated overflowing child. Layer blur expands
    // the complete union once, even if it was authored after the shader cut.
    for effect in ordinary_effects(node) {
        if let (Some(silhouette), Effect::DropShadow(shadow)) = (silhouette, effect) {
            if !shadow.inner {
                let offset = translate_rect(silhouette, shadow.offset_x, shadow.offset_y)?;
                let spread = outset_rect(offset, shadow.blur * FILTER_OUTSET_PER_RADIUS)?;
                visual = union_options(visual, Some(spread))?;
            }
        }
    }
    let sigma = blur_sigmas(node).ok_or(())?.layer;
    let visual = visual
        .map(|rect| outset_rect(rect, sigma * 3.0))
        .transpose()?;
    apply_node_transform(node, visual, include_transform)
}
