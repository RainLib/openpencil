//! Draw an explicit open segment cap without involving backend stroke defaults.

use super::{PaintCx, PaintNodeOptions, Rect, SceneNode};

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    rect: Rect,
    options: &PaintNodeOptions<'_, '_>,
) -> bool {
    if options.mask_source || !options.zoom.is_finite() || options.zoom <= 0.0 {
        return false;
    }
    let Some(outline) = options
        .details
        .stroke_geometry
        .and_then(|g| g.open_segment(node))
    else {
        return false;
    };
    let Some(stroke) = node.stroke else {
        return false;
    };
    // Uniformly scale the document contour. Fitting its own bounding box
    // into the node rect would erase the half-width cap extension.
    cx.backend.fill_svg_path_with_fill_rule(
        &outline.path,
        rect.origin + outline.start * options.zoom,
        options.zoom,
        1.0,
        stroke.color,
        false,
    );
    true
}
