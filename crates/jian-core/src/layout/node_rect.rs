//! Reading solved document-space geometry, with opt-in subpixel precision.

use super::{rect, LayoutEngine, NodeKey, Rect};

impl LayoutEngine {
    /// Absolute scene-coord rect for `key`: taffy's `layout.location` is
    /// relative to the node's flex parent, so we walk up the parent
    /// chain and accumulate each ancestor's location offset.
    ///
    /// Cycle-bound the walk at the parent map's len: a legitimate
    /// ancestor chain is at most that long. The map is `pub(crate)`
    /// so a logic bug elsewhere could in principle install a cycle;
    /// detecting it returns `None` (same shape as the existing
    /// "missing layout" early-out) rather than hanging every paint
    /// frame.
    pub fn node_rect(&self, key: NodeKey) -> Option<Rect> {
        // Plan 19 D1: preload short-circuit. Snapshot rects are
        // already in absolute scene coords (mirroring `node_rect`'s
        // post-compute output), so no parent-chain walk is needed.
        if let Some(r) = self.preload.get(key) {
            return Some(*r);
        }
        let id = self.map.get(key)?;
        let l = self.tree.layout(*id).ok()?;
        let (mut ax, mut ay) = (l.location.x, l.location.y);
        let (w, h) = (l.size.width, l.size.height);
        let mut cur = key;
        let max_steps = self.parent.len();
        let mut steps = 0usize;
        while let Some(&p) = self.parent.get(cur) {
            if steps > max_steps {
                return None;
            }
            let pid = self.map.get(p)?;
            let pl = self.tree.layout(*pid).ok()?;
            ax += pl.location.x;
            ay += pl.location.y;
            cur = p;
            steps += 1;
        }
        if !self.is_origin_normalized(cur) {
            if let Some((x, y)) = self.root_origins.get(cur) {
                ax += x;
                ay += y;
            }
        }
        Some(rect(ax, ay, w, h))
    }

    /// Absolute scene-coordinate rect used by runtime hit-testing and host
    /// overlays. `node_rect` already restores a non-responsive document
    /// root's authored origin; responsive viewport roots are normalized to
    /// `(0, 0)` by `override_root_for_viewport`.
    pub(crate) fn node_scene_rect(
        &self,
        doc: &crate::document::RuntimeDocument,
        key: NodeKey,
    ) -> Option<Rect> {
        doc.tree.nodes.get(key)?;
        self.node_rect(key)
    }

    /// Read the unrounded rects from the last Taffy solve for selected nodes.
    /// This does not run layout again or change the rounded geometry exposed
    /// by subsequent calls to `node_rect`. Design-surface paths can use exact
    /// solved coordinates without changing normal widget or runtime layout.
    /// Preloaded geometry is already in document space and is returned as-is.
    pub fn node_rects_unrounded(&mut self, keys: &[NodeKey]) -> Vec<(NodeKey, Rect)> {
        self.tree.disable_rounding();
        let result = keys
            .iter()
            .filter_map(|&key| self.node_rect(key).map(|bounds| (key, bounds)))
            .collect();
        self.tree.enable_rounding();
        result
    }
}
