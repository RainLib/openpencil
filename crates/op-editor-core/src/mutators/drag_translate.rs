//! Canonical coordinate updates during Move and pointer drags.

use crate::{walkers, EditorState, NodeId};
use std::collections::HashSet;

impl EditorState {
    /// Translate every node in the selection set by `(dx, dy)` doc
    /// px. Containers carry their subtree (child coords are parent-
    /// relative); an ancestor-already-in-set dedup stops descendants
    /// shifting twice. A child of an auto-layout (flex) parent is
    /// engine-positioned; materializing x/y here flips it to
    /// `Position::Absolute` in jian-core and detaches it from flex
    /// flow, so such a node is skipped (a free drag of it is a no-op).
    ///
    /// Single selection stops at its matching path. Multi-selection
    /// previously this ran three full-tree walks (`is_flow_child_of_flex`
    /// / `is_ancestor_in_set` / `find_node_mut`) PER selected id —
    /// O(|selection| × nodes), near-quadratic on select-all. The editable
    /// set is collected once into a `HashSet<&str>` and
    /// [`walkers::translate_editable_subtree`] threads both skip
    /// conditions down the recursion as it descends, so the whole tree
    /// is visited exactly once regardless of selection size.
    pub fn translate_selected(&mut self, dx: f64, dy: f64) -> bool {
        if self.selection.set.is_empty() || (dx == 0.0 && dy == 0.0) {
            return false;
        }
        if let [id] = self.selection.set.as_slice() {
            if !self.is_editable(id) {
                return false;
            }
            let id = id.clone();
            let translated =
                walkers::translate_first_match(self.active_children_mut(), &id, dx, dy, false)
                    .unwrap_or(false);
            if translated {
                self.mark_document_changed();
            }
            return translated;
        }
        // Owned, not borrowed from `self.selection` — the `HashSet<&str>`
        // built below borrows these local `NodeId`s instead, so it can
        // coexist with the `&mut self` borrow `active_children_mut()`
        // needs.
        let editable: Vec<NodeId> = self
            .selection
            .set
            .iter()
            .filter(|id| self.is_editable(id))
            .cloned()
            .collect();
        if editable.is_empty() {
            return false;
        }
        let editable_set: HashSet<&str> = editable.iter().map(NodeId::as_str).collect();
        let children = self.active_children_mut();
        let translated =
            walkers::translate_editable_subtree(children, &editable_set, dx, dy, false, false);
        if translated {
            self.mark_document_changed();
        }
        translated
    }
}
