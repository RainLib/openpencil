//! Painted bounds for the SVG viewBox, including admitted File filter regions.

use super::{composite, transform::apply_clip_bounds, LayerBlurs};
use crate::layout_scene::{SceneNode, ScenePage};
use crate::scene_bounds::{node_transform, normalize_rect, BoundsAcc, PaintCornerRules};
use crate::Rect;

pub(super) fn page_bounds(page: &ScenePage, filters: &LayerBlurs) -> Option<Rect> {
    let mut acc = BoundsAcc::new();
    for n in &page.children {
        collect_bounds(n, glam::Affine2::IDENTITY, filters, &mut acc);
    }
    acc.into_rect()
}

/// SVG export counts gradient and image fills as own paint.
const SVG_PAINT_RULES: PaintCornerRules = PaintCornerRules {
    gradient_paints: true,
    image_paints: true,
};

pub(super) fn collect_bounds(
    n: &SceneNode,
    parent_xform: glam::Affine2,
    filters: &LayerBlurs,
    acc: &mut BoundsAcc,
) {
    if n.hidden {
        return;
    }
    let local_xform = parent_xform * node_transform(n);
    let corners = match filters.get(&n.id) {
        Some(filter) => Some(rect_corners(filter.region, 0.0)),
        None => own_paint_corners(n),
    };
    if let Some(local_corners) = corners {
        for p in local_corners {
            let w = local_xform.transform_point2(p);
            acc.add(w.x, w.y, w.x, w.y);
        }
    }
    if n.clip_content && !n.children.is_empty() && n.bounds.size.x > 0.0 && n.bounds.size.y > 0.0 {
        let mut child_acc = BoundsAcc::new();
        for child in n.visible_children() {
            collect_bounds(child, local_xform, filters, &mut child_acc);
        }
        if let Some(visible) = child_acc
            .into_rect()
            .and_then(|bounds| apply_clip_bounds(bounds, n.bounds, local_xform))
        {
            acc.add(
                visible.origin.x,
                visible.origin.y,
                visible.origin.x + visible.size.x,
                visible.origin.y + visible.size.y,
            );
        }
        return;
    }
    for child in n.visible_children() {
        collect_bounds(child, local_xform, filters, acc);
    }
}

fn own_paint_corners(n: &SceneNode) -> Option<Vec<glam::Vec2>> {
    if composite::has_widget_visual(n) {
        // An empty input still paints its surface, placeholder and icons.
        // Its degraded Text kind must not make the export appear empty.
        let pad = n.stroke.map_or(0.0, |stroke| stroke.width.max(0.0) / 2.0);
        return Some(rect_corners(normalize_rect(n.bounds), pad));
    }
    crate::scene_bounds::own_paint_corners(n, SVG_PAINT_RULES)
}

fn rect_corners(r: Rect, pad: f32) -> Vec<glam::Vec2> {
    let x = r.origin.x;
    let y = r.origin.y;
    let right = x + r.size.x;
    let bottom = y + r.size.y;
    vec![
        glam::Vec2::new(x - pad, y - pad),
        glam::Vec2::new(right + pad, y - pad),
        glam::Vec2::new(right + pad, bottom + pad),
        glam::Vec2::new(x - pad, bottom + pad),
    ]
}
