//! Canvas Paste here for the measured document-local clipboard path.

use std::collections::HashSet;

use crate::geometry::{own_bounds, union_of, DocRect};
use crate::state::CanvasClipboardPlacement;
use crate::{EditorState, IdAllocError, IdAllocator, NodeId, PenNodeExt, Point2D};
use jian_ops_schema::node::{container::LayoutMode, PenNode};

use super::PastePlacement;

pub(super) fn capture(
    roots: &[PenNode],
    copied: &[&PenNode],
    mut resolved: impl FnMut(&PenNode) -> Option<DocRect>,
) -> Option<CanvasClipboardPlacement> {
    let roots: HashSet<_> = roots.iter().map(std::ptr::from_ref).collect();
    let mut ids = Vec::with_capacity(copied.len());
    let mut boxes = Vec::with_capacity(copied.len());
    for &node in copied {
        if !roots.contains(&std::ptr::from_ref(node)) {
            return None;
        }
        ids.push(NodeId::new_opt(node.id_str())?);
        boxes.push(copy_bounds(node, &mut resolved)?);
    }
    Some(CanvasClipboardPlacement {
        roots: ids,
        bounds: valid_box(union_of(boxes.into_iter()))?,
    })
}

fn copy_bounds(
    node: &PenNode,
    resolved: &mut impl FnMut(&PenNode) -> Option<DocRect>,
) -> Option<DocRect> {
    let base = node.base();
    let rotation = base.rotation.unwrap_or_default();
    let authored = own_bounds(node);
    if !rotation.is_finite()
        || !authored.x.is_finite()
        || !authored.y.is_finite()
        || base.flip_x == Some(true)
        || base.flip_y == Some(true)
    {
        return None;
    }
    let unrotated = rotation.rem_euclid(360.0) == 0.0;
    match node {
        PenNode::Rectangle(rect) if node.children().is_none_or(|children| children.is_empty()) => {
            // Keep the R147 f64 authored extent for a literal unturned Rectangle.
            let literal = valid_box(authored)?;
            if unrotated {
                Some(literal)
            } else if rect.container.stroke.is_none()
                && rect.container.effects.as_ref().is_none_or(Vec::is_empty)
                && rect
                    .container
                    .corner_radius
                    .as_ref()
                    .is_none_or(|radius| radius.as_quad_px() == Some([0.0; 4]))
            {
                // For a turned plain rectangle the layout envelope is measured.
                // No extrapolation to paint outsets or nonrectangular corners.
                valid_box(resolved(node)?)
            } else {
                None
            }
        }
        PenNode::Text(_) if unrotated => valid_box(resolved(node)?),
        PenNode::Frame(frame)
            if unrotated
                && frame.reusable != Some(true)
                && matches!(frame.container.layout, None | Some(LayoutMode::None)) =>
        {
            valid_box(authored)?;
            valid_box(resolved(node)?)
        }
        _ => None,
    }
}

fn valid_box(bounds: DocRect) -> Option<DocRect> {
    (bounds.w > 0.0
        && bounds.h > 0.0
        && [bounds.x, bounds.y, bounds.x + bounds.w, bounds.y + bounds.h]
            .into_iter()
            .all(f64::is_finite))
    .then_some(bounds)
}

impl EditorState {
    fn canvas_clipboard_delta(&self, point: Point2D) -> Option<[f64; 2]> {
        let CanvasClipboardPlacement {
            roots,
            bounds: union,
        } = self.clipboard_canvas_placement.as_ref()?;
        if self.clipboard.is_empty()
            || roots.len() != self.clipboard.len()
            || !self
                .clipboard
                .iter()
                .zip(roots)
                .all(|(node, id)| node.id_str() == id.as_str())
        {
            return None;
        }
        let [x, y] = [f64::from(point.x), f64::from(point.y)];
        let delta = [x - union.x, y - union.y];
        // If extreme authored coordinates lose the box or the cursor to
        // cancellation, this payload cannot be placed at canvas precision.
        (union.w > 0.0
            && union.h > 0.0
            && [(union.x + delta[0]) as f32, (union.y + delta[1]) as f32] == [point.x, point.y]
            && [delta[0], delta[1], x + union.w, y + union.h]
                .into_iter()
                .all(f64::is_finite))
        .then_some(delta)
    }

    /// Paste the copied layout union's top-left at a document point.
    /// Unsupported payloads decline as a whole without changing history.
    pub fn paste_canvas_clipboard_with_allocator(
        &mut self,
        allocator: &mut dyn IdAllocator,
        point: Point2D,
    ) -> Result<bool, IdAllocError> {
        let Some(delta) = self.canvas_clipboard_delta(point) else {
            return Ok(false);
        };
        let before = self.snapshot_for_history();
        if self
            .paste_clipboard_to(
                allocator,
                PastePlacement::CanvasOffset(delta),
                None,
                Some(0),
            )?
            .is_empty()
        {
            return Ok(false);
        }
        self.history_push_past(before);
        Ok(true)
    }
}

#[cfg(test)]
#[path = "clipboard_canvas_tests.rs"]
mod tests;
