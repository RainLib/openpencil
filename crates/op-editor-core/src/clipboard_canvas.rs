//! Canvas Paste here for the measured document-local clipboard path.

use std::collections::HashSet;

use crate::geometry::{own_bounds, union_of, DocRect};
use crate::{EditorState, IdAllocError, IdAllocator, NodeId, PenNodeExt, Point2D};
use jian_ops_schema::node::PenNode;

use super::PastePlacement;

pub(super) fn copied_root_ids(roots: &[PenNode], copied: &[&PenNode]) -> Option<Vec<NodeId>> {
    let roots: HashSet<_> = roots.iter().map(std::ptr::from_ref).collect();
    copied
        .iter()
        .map(|&node| {
            if !roots.contains(&std::ptr::from_ref(node)) {
                return None;
            }
            NodeId::new_opt(node.id_str())
        })
        .collect()
}

fn rectangle_bounds(node: &PenNode) -> Option<DocRect> {
    // Start with the verified root Rectangle case. Rotated, nested,
    // or layout-dependent geometry needs a resolved copy-space box.
    let base = node.base();
    if !matches!(node, PenNode::Rectangle(_))
        || node.children().is_some_and(|children| !children.is_empty())
        || base.rotation.unwrap_or_default().rem_euclid(360.0) != 0.0
        || base.flip_x == Some(true)
        || base.flip_y == Some(true)
    {
        return None;
    }
    let bounds = own_bounds(node);
    (bounds.w > 0.0
        && bounds.h > 0.0
        && [bounds.x, bounds.y, bounds.x + bounds.w, bounds.y + bounds.h]
            .into_iter()
            .all(f64::is_finite))
    .then_some(bounds)
}

impl EditorState {
    fn canvas_clipboard_delta(&self, point: Point2D) -> Option<[f64; 2]> {
        let roots = self.clipboard_canvas_roots.as_ref()?;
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
        let bounds: Vec<_> = self
            .clipboard
            .iter()
            .map(rectangle_bounds)
            .collect::<Option<_>>()?;
        let union = union_of(bounds.into_iter());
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

    /// Paste the copied rectangle union's top-left at a document point.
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
