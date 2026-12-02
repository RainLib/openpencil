//! Paint a measured sharp rectangle outline with the existing AA path fill.

use super::inner_shadow::{ShadowPass, Silhouette};
use super::{paint_fill_layers, paint_node_fill, PaintCx, PaintNodeOptions, Rect, SceneNode};

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    rect: Rect,
    options: &PaintNodeOptions<'_, '_>,
    inset: Option<&ShadowPass<'_>>,
) -> bool {
    if options.mask_source {
        return false;
    }
    let Some((path, outer)) = options
        .details
        .stroke_geometry
        .and_then(|paths| paths.placed_outline(node, rect, options.zoom))
    else {
        return false;
    };
    let Some(stroke) = node.stroke else {
        return false;
    };
    if !paint_fill_layers(cx, node, rect, options.zoom) {
        paint_node_fill(cx, node, rect, options.zoom, node.fill);
    }
    if let Some(inset) = inset {
        inset.paint(cx, Silhouette::box_shape(node, rect, options.zoom));
    }
    cx.backend
        .fill_svg_path_in_rect_with_fill_rule(&path, outer, stroke.color, true);
    true
}
