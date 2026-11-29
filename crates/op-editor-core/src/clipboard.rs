//! Editor clipboard ops — `Cmd+C` / `Cmd+X` / `Cmd+V` parity.
//!
//! The clipboard buffer is a `Vec<PenNode>` carried on
//! `EditorState`. Copy / cut fill it; paste reads it (clones, so
//! repeated paste works). Cut is atomic — a failed delete leg
//! restores the prior clipboard so a no-op cut looks like a no-op.

use crate::id_allocator::{IdAllocError, IdAllocator, SequentialIdAllocator};
use crate::node_id::NodeId;
use crate::pen_node_ext::PenNodeExt;
use crate::state::EditorState;
use crate::walkers::{self, find_node};
use crate::{Point2D, Rect};
use jian_ops_schema::node::PenNode;

#[path = "clipboard_canvas.rs"]
mod canvas;

#[path = "clipboard_layer_json.rs"]
mod layer_json;

#[path = "clipboard_layer_position.rs"]
mod layer_position;

#[path = "clipboard_layer_replace.rs"]
mod layer_replace;

#[path = "clipboard_layer_target.rs"]
mod layer_target;

/// Current professional editor aperture, mapped to document space at
/// activation. The top chrome clips visibility without offsetting the
/// placement centre vertically.
#[derive(Clone, Copy)]
pub struct LayerPasteView {
    pub visible: Rect,
    pub centre: Point2D,
}

#[derive(Clone, Copy)]
enum PastePlacement {
    ShortcutOffset(f64),
    CanvasOffset([f64; 2]),
    InPlace,
    AtLocal([f64; 2]),
}

impl PastePlacement {
    fn apply(self, clone: &mut PenNode) {
        match self {
            Self::ShortcutOffset(offset) => walkers::translate_subtree(clone, offset, offset),
            Self::CanvasOffset([dx, dy]) => walkers::translate_subtree(clone, dx, dy),
            Self::InPlace => {}
            Self::AtLocal([x, y]) => {
                clone.base_mut().x = Some(x);
                clone.base_mut().y = Some(y);
            }
        }
    }
}

impl EditorState {
    /// `Cmd+C`: deep-clone the selected nodes (ids preserved) into
    /// the clipboard. True iff anything was copied.
    pub fn copy_selected(&mut self) -> bool {
        self.copy_selected_with_canvas_bounds(|_| None)
    }

    /// Document-local Copy with a host's current layout for Paste here.
    /// The resolver is only used for supported roots that need a scene box.
    /// It cannot alter the ordinary clipboard payload.
    pub fn copy_selected_with_canvas_bounds(
        &mut self,
        resolved: impl FnMut(&PenNode) -> Option<crate::DocRect>,
    ) -> bool {
        if self.selection.set.is_empty() {
            return false;
        }
        let roots = self.active_children();
        let sources: Vec<_> = self
            .selection
            .set
            .iter()
            .filter_map(|id| find_node(roots, id))
            .collect();
        if sources.is_empty() {
            return false;
        }
        let canvas_placement = canvas::capture(roots, &sources, resolved);
        let buf = sources.into_iter().cloned().collect();
        self.clipboard_canvas_placement = canvas_placement;
        self.clipboard = buf;
        true
    }

    /// `Cmd+X`: copy the selection then delete it. Atomic — a
    /// failed delete restores the prior clipboard.
    pub fn cut_selected(&mut self) -> bool {
        let saved = std::mem::take(&mut self.clipboard);
        let saved_placement = self.clipboard_canvas_placement.take();
        if self.copy_selected() && self.delete_selected() {
            return true;
        }
        self.clipboard = saved;
        self.clipboard_canvas_placement = saved_placement;
        false
    }

    /// `Cmd+V`: paste the clipboard nodes, anchored to the active
    /// selection (TS `use-clipboard-shortcuts.ts:66-90`): a container
    /// anchor receives the clones as its last children; a leaf anchor
    /// makes them siblings inserted right after it; no / stale anchor
    /// falls back to top level. Clones offset by `offset_doc_px` and
    /// mint fresh ids; the selection becomes the new ids (anchor =
    /// FIRST pasted id, TS `setSelection(newIds, newIds[0])`).
    /// Returns the new ids, or empty on no-op (empty clipboard / id
    /// overflow).
    pub fn paste_clipboard(&mut self, next_id: &mut u64, offset_doc_px: f64) -> Vec<NodeId> {
        let Ok(mut allocator) = SequentialIdAllocator::for_document(&self.doc, *next_id) else {
            return Vec::new();
        };
        let result = self
            .paste_clipboard_with_allocator(&mut allocator, offset_doc_px)
            .unwrap_or_default();
        if !result.is_empty() {
            *next_id = allocator.next_counter();
        }
        result
    }

    /// Allocator-aware form of [`Self::paste_clipboard`].
    pub fn paste_clipboard_with_allocator(
        &mut self,
        allocator: &mut dyn IdAllocator,
        offset_doc_px: f64,
    ) -> Result<Vec<NodeId>, IdAllocError> {
        if self.clipboard.is_empty() {
            return Ok(Vec::new());
        }
        let anchor = self.selection.set.first().cloned();
        let children = self.active_children();
        // Resolve the paste target before any mutation.
        let (parent, insert_index) = match anchor
            .as_ref()
            .and_then(|a| walkers::find_node(children, a).map(|n| n.children().is_some()))
        {
            // Container anchor: paste inside, appended at the end.
            Some(true) => (anchor.clone(), None),
            // Leaf anchor: paste as siblings right after it.
            Some(false) => match walkers::find_parent_and_index(children, anchor.as_ref().unwrap())
            {
                Some((p, idx)) => (p, Some(idx + 1)),
                None => (None, None),
            },
            // Nothing selected (or stale id): top-level append.
            None => (None, None),
        };
        self.paste_clipboard_to(
            allocator,
            PastePlacement::ShortcutOffset(offset_doc_px),
            parent.as_ref(),
            insert_index,
        )
    }

    /// The Layers menu resolves known sibling and cross-frame targets.
    /// Other clipboard/target combinations retain the existing shortcut path.
    pub fn can_paste_layer_clipboard(&self, target: &NodeId) -> bool {
        layer_target::resolve(self, target).is_some()
    }

    /// Insert at the front of the resolved group. Keep authored coordinates
    /// except for the measured root viewport and cross-frame centring cases.
    /// Record only a real insertion in history.
    pub fn paste_layer_clipboard_with_allocator(
        &mut self,
        target: &NodeId,
        allocator: &mut dyn IdAllocator,
        view: Option<LayerPasteView>,
    ) -> Result<bool, IdAllocError> {
        let Some(destination) = layer_target::resolve(self, target) else {
            return Ok(false);
        };
        let placement = match (
            destination.centred_origin,
            destination.parent.as_ref(),
            view,
        ) {
            (Some(local), _, _) => PastePlacement::AtLocal(local),
            (None, None, Some(view)) => {
                layer_position::offscreen_root_origin(&self.clipboard[0], view)
                    .map_or(PastePlacement::InPlace, PastePlacement::AtLocal)
            }
            // Pen does not consistently use the root placement for nested
            // same-group samples. Preserve their existing local coordinates.
            _ => PastePlacement::InPlace,
        };
        let snapshot = self.snapshot_for_history();
        let ids =
            self.paste_clipboard_to(allocator, placement, destination.parent.as_ref(), Some(0))?;
        let Some(id) = ids.first() else {
            return Ok(false);
        };
        if destination.centred_origin.is_some() {
            self.expand_layer_ancestors(id);
        }
        self.history_push_past(snapshot);
        Ok(true)
    }

    fn paste_clipboard_to(
        &mut self,
        allocator: &mut dyn IdAllocator,
        placement: PastePlacement,
        parent: Option<&NodeId>,
        mut insert_index: Option<usize>,
    ) -> Result<Vec<NodeId>, IdAllocError> {
        let mut taken = self.collect_node_ids();
        let originals = self.clipboard.clone();
        let mut staged_children = self.active_children().to_vec();
        let children = &mut staged_children;
        let mut new_ids: Vec<NodeId> = Vec::with_capacity(originals.len());
        for original in &originals {
            // TS quirk ported verbatim (use-clipboard-shortcuts.ts:
            // 93-103): pasting a reusable component mints a Ref
            // INSTANCE next to the LIVE component (the
            // `duplicateNode` path), not at the paste anchor — and
            // does not advance the sibling insert cursor. A deleted
            // or no-longer-reusable component falls through to a
            // plain clone at the anchor.
            if let (PastePlacement::ShortcutOffset(offset), PenNode::Frame(f)) =
                (placement, original)
            {
                if f.reusable == Some(true) {
                    let cid = NodeId::new(f.base.id.clone());
                    let live_reusable = walkers::find_node(children, &cid).is_some_and(
                        |n| matches!(n, PenNode::Frame(fr) if fr.reusable == Some(true)),
                    );
                    if live_reusable {
                        if let Some(minted) = crate::mutators::duplicate_in_children_with_allocator(
                            children, &cid, allocator, &mut taken, offset,
                        )? {
                            new_ids.push(minted);
                            continue;
                        }
                    }
                }
            }
            let mut clone = if matches!(placement, PastePlacement::CanvasOffset(_)) {
                walkers::deep_clone_preserving_children(original, allocator, &mut taken)?
            } else {
                walkers::deep_clone_with_allocator(original, allocator, &mut taken)?
            };
            placement.apply(&mut clone);
            let id = NodeId::new_opt(clone.id_str());
            let inserted = if let (PastePlacement::AtLocal(_), Some(frame_id)) = (placement, parent)
            {
                // Exact local placement with a parent is restricted to the
                // verified top-level Frame path. Do not walk mutable children
                // of unrelated nodes and materialize empty arrays in them.
                let Some(PenNode::Frame(frame)) = children
                    .iter_mut()
                    .find(|node| node.id_str() == frame_id.as_str())
                else {
                    continue;
                };
                walkers::insert_into_parent(
                    frame.children.get_or_insert_with(Vec::new),
                    None,
                    insert_index,
                    clone,
                )
            } else {
                walkers::insert_into_parent(children, parent, insert_index, clone)
            };
            if !inserted {
                continue;
            }
            if let Some(id) = id {
                new_ids.push(id);
            }
            // Blank canvas Paste here pushes each clone in front of the
            // previous one. Layers and shortcuts retain their old order.
            if !matches!(placement, PastePlacement::CanvasOffset(_)) {
                if let Some(ix) = insert_index.as_mut() {
                    *ix += 1;
                }
            }
        }
        if !new_ids.is_empty() {
            *self.active_children_mut() = staged_children;
            self.selection.anchor = new_ids[0].clone();
            self.selection.set = new_ids.clone();
        }
        Ok(new_ids)
    }
}
