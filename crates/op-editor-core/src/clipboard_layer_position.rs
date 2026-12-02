//! Authored placement of ordinary Layers clipboard shapes.

use super::LayerPasteView;
use crate::PenNodeExt;
use jian_ops_schema::{node::PenNode, sizing::SizeLimits, style::PenFill};

fn fixed_untransformed_bounds(node: &PenNode) -> Option<[f64; 4]> {
    let b = node.base();
    if b.rotation.unwrap_or(0.0) != 0.0
        || b.flip_x == Some(true)
        || b.flip_y == Some(true)
        || b.visible == Some(false)
        || b.enabled.is_some()
        || b.pin == Some(true)
        || b.mask_type.is_some()
        || b.constraints.is_some()
        || b.animations.as_ref().is_some_and(|a| !a.is_empty())
    {
        return None;
    }
    let bounds @ [_, _, w, h] = [b.x?, b.y?, node.width_px()?, node.height_px()?];
    (w > 0.0 && h > 0.0 && bounds.into_iter().all(f64::is_finite)).then_some(bounds)
}

fn simple_shape_bounds(source: &PenNode) -> Option<[f64; 4]> {
    let (fill, has_stroke_or_effects, limits) = match source {
        PenNode::Rectangle(r)
            if r.children.as_ref().is_none_or(Vec::is_empty)
                && !source.is_auto_layout_container() =>
        {
            (
                &r.container.fill,
                r.container.stroke.is_some()
                    || !r.container.effects.as_ref().is_none_or(Vec::is_empty),
                r.container.limits,
            )
        }
        PenNode::Ellipse(e)
            if e.inner_radius.unwrap_or(0.0) == 0.0
                && e.start_angle.unwrap_or(0.0) == 0.0
                && e.sweep_angle.unwrap_or(360.0).abs() == 360.0 =>
        {
            (
                &e.fill,
                e.stroke.is_some() || !e.effects.as_ref().is_none_or(Vec::is_empty),
                e.limits,
            )
        }
        _ => return None,
    };
    if has_stroke_or_effects
        || limits != SizeLimits::default()
        || fill
            .iter()
            .flatten()
            .any(|paint| !matches!(paint, PenFill::Solid(_)))
    {
        // Unknown paint or layout extents retain the R45 position.
        return None;
    }
    fixed_untransformed_bounds(source)
}

pub(super) fn plain_frame_size(node: &PenNode) -> Option<[f64; 2]> {
    let PenNode::Frame(frame) = node else {
        return None;
    };
    if node.is_auto_layout_container()
        || frame.base.locked == Some(true)
        || frame.container.limits != SizeLimits::default()
        || frame.container.padding.is_some()
        || frame.reusable == Some(true)
        || frame.slot.is_some()
        || frame.bindings.is_some()
        || frame.state.is_some()
        || frame.breakpoint.is_some()
    {
        return None;
    }
    let [_, _, w, h] = fixed_untransformed_bounds(node)?;
    Some([w, h])
}

/// The verified cross-parent slice writes a fixed rectangle's origin in
/// destination-frame coordinates, independent of the clicked child or camera.
pub(super) fn centred_frame_origin(source: &PenNode, frame: &PenNode) -> Option<[f64; 2]> {
    if !matches!(source, PenNode::Rectangle(_)) || source.base().locked == Some(true) {
        return None;
    }
    let [_, _, w, h] = simple_shape_bounds(source)?;
    let [fw, fh] = plain_frame_size(frame)?;
    (w <= fw && h <= fh).then_some([(fw - w) * 0.5, (fh - h) * 0.5])
}

/// An intersecting source keeps its authored position, even if its centre is
/// behind a side panel. A completely outside root shape is centred in the
/// current working band. The clipboard snapshot, not the live target row,
/// supplies the original coordinates and dimensions.
pub(super) fn offscreen_root_origin(source: &PenNode, view: LayerPasteView) -> Option<[f64; 2]> {
    let [x, y, w, h] = simple_shape_bounds(source)?;
    let left = f64::from(view.visible.origin.x);
    let top = f64::from(view.visible.origin.y);
    let span = f64::from(view.visible.size.x);
    let height = f64::from(view.visible.size.y);
    let cx = f64::from(view.centre.x);
    let cy = f64::from(view.centre.y);
    if ![left, top, span, height, cx, cy]
        .into_iter()
        .all(f64::is_finite)
        || span <= 0.0
        || height <= 0.0
    {
        return None;
    }
    let overlaps = x < left + span && x + w > left && y < top + height && y + h > top;
    (!overlaps).then_some([cx - w / 2.0, cy - h / 2.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::rect;
    use crate::{Point2D, Rect};

    #[test]
    fn partly_visible_and_unmeasured_shapes_keep_their_authored_position() {
        let view = LayerPasteView {
            visible: Rect::xywh(400.0, 52.0, 200.0, 748.0),
            centre: Point2D::new(500.0, 400.0),
        };
        let mut card = rect("c", "Card", 595.0, 60.0, 80.0, 60.0);
        assert_eq!(offscreen_root_origin(&card, view), None);
        card.base_mut().x = Some(601.0);
        assert_eq!(offscreen_root_origin(&card, view), Some([460.0, 370.0]));
        card.base_mut().rotation = Some(45.0);
        assert_eq!(offscreen_root_origin(&card, view), None);
        let header = rect("t", "Header", 420.0, 8.0, 80.0, 40.0);
        assert_eq!(offscreen_root_origin(&header, view), Some([460.0, 380.0]));
    }
}
