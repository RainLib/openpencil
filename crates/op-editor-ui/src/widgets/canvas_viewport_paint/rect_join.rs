//! Paint a measured sharp rectangle outline with the existing AA path fill.

use super::{paint_fill_layers, paint_node_fill, PaintCx, PaintNodeOptions, Rect, SceneNode};

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    rect: Rect,
    options: &PaintNodeOptions<'_, '_>,
) -> bool {
    if options.mask_source {
        return false;
    }
    let Some(path) = options
        .details
        .rect_strokes
        .and_then(|paths| paths.outline(node))
    else {
        return false;
    };
    let Some(stroke) = node.stroke else {
        return false;
    };
    let w = stroke.width * options.zoom;
    if !w.is_finite() || w <= 0.0 {
        return false;
    }
    if !paint_fill_layers(cx, node, rect, options.zoom) {
        paint_node_fill(cx, node, rect, options.zoom, node.fill);
    }
    let outer = Rect::xywh(
        rect.origin.x - w / 2.0,
        rect.origin.y - w / 2.0,
        rect.size.x + w,
        rect.size.y + w,
    );
    cx.backend
        .fill_svg_path_in_rect_with_fill_rule(&path, outer, stroke.color, true);
    true
}
