//! Same-group Layers replacement for ordinary fixed-size rectangles.

use super::layer_position;
use crate::{EditorState, IdAllocError, IdAllocator, NodeId, PenNodeExt};
use jian_ops_schema::{
    node::{CornerRadius, PenNode},
    sizing::SizeLimits,
    style::PenFill,
};
use op_util::hex_color::{parse_hex_rgba8, HexOptions};

struct Replacement<'a> {
    source: &'a PenNode,
    parent_slot: Option<usize>,
    slot: usize,
    origin: [f64; 2],
}

/// Visual corner offset from the authored origin. OpenPencil pivots leaf
/// rectangles at their own center, so the two measured quarter turns
/// swap the visual extents in the same way. Pen's clipboard uses a
/// different rotation anchor. Match the visible corner, not its raw x/y.
fn simple_rectangle(node: &PenNode) -> Option<([f64; 2], [f64; 2])> {
    let PenNode::Rectangle(rect) = node else {
        return None;
    };
    let base = &rect.base;
    let container = &rect.container;
    if base.locked == Some(true)
        || base.visible == Some(false)
        || base.enabled.is_some()
        || base.flip_x == Some(true)
        || base.flip_y == Some(true)
        || base.pin == Some(true)
        || base.mask_type.is_some()
        || base.constraints.is_some()
        || base
            .opacity
            .as_ref()
            .is_some_and(|o| o.as_number() != Some(1.0))
        || base.blend_mode.is_some()
        || base.theme.is_some()
        || base.transition.is_some()
        || base.animations.as_ref().is_some_and(|a| !a.is_empty())
        || rect.children.as_ref().is_some_and(|c| !c.is_empty())
        || rect.state.is_some()
        || rect.bindings.is_some()
        || rect.events.is_some()
        || rect.lifecycle.is_some()
        || rect.semantics.is_some()
        || rect.gestures.is_some()
        || rect.route.is_some()
        || node.is_auto_layout_container()
        || container.limits != SizeLimits::default()
        || !matches!(
            container.corner_radius,
            None | Some(CornerRadius::Uniform(0.0))
        )
        || container.stroke.is_some()
        || container.effects.as_ref().is_some_and(|e| !e.is_empty())
        || container.audio_tracks.is_some()
        || container.sticky_children.is_some()
    {
        return None;
    }
    let [PenFill::Solid(fill)] = container.fill.as_deref()? else {
        return None;
    };
    if fill.opacity.is_some_and(|v| v != 1.0)
        || fill.blend_mode.is_some()
        || parse_hex_rgba8(&fill.color, HexOptions::LENIENT)?[3] != 255
    {
        return None;
    }
    let [x, y, w, h] = [
        base.x.unwrap_or(0.0),
        base.y.unwrap_or(0.0),
        node.width_px()?,
        node.height_px()?,
    ];
    if w <= 0.0 || h <= 0.0 || ![x, y, w, h].into_iter().all(f64::is_finite) {
        return None;
    }
    let offset = match base.rotation.unwrap_or(0.0).rem_euclid(360.0) {
        0.0 => [0.0, 0.0],
        90.0 | 270.0 => [(w - h) * 0.5, (h - w) * 0.5],
        _ => return None,
    };
    Some(([x, y], offset))
}

fn resolve<'a>(state: &'a EditorState, target: &NodeId) -> Option<Replacement<'a>> {
    if state.selection_count() != 1 || !state.is_selected(target) {
        return None;
    }
    let [source] = state.clipboard.as_slice() else {
        return None;
    };
    let source_id = NodeId::new_opt(source.id_str())?;
    if &source_id == target
        || [&source_id, target].into_iter().any(|id| {
            state.ui.variables.fill_refs.contains_key(id)
                || state.ui.variables.stroke_refs.contains_key(id)
        })
    {
        return None;
    }
    let (_, source_offset) = simple_rectangle(source)?;
    let roots = state.active_children();
    let locate = |siblings: &'a [PenNode], parent_slot| {
        let (slot, dst) = siblings
            .iter()
            .enumerate()
            .find(|(_, n)| n.id_str() == target.as_str())?;
        let live = siblings.iter().find(|n| n.id_str() == source_id.as_str())?;
        simple_rectangle(live)?;
        let ([x, y], [dx, dy]) = simple_rectangle(dst)?;
        let origin = [x + dx - source_offset[0], y + dy - source_offset[1]];
        origin
            .into_iter()
            .all(f64::is_finite)
            .then_some(Replacement {
                source,
                parent_slot,
                slot,
                origin,
            })
    };
    locate(roots, None).or_else(|| {
        roots.iter().enumerate().find_map(|(i, node)| {
            layer_position::plain_frame_size(node)?;
            let PenNode::Frame(frame) = node else {
                return None;
            };
            if frame.container.sticky_children.is_some() || frame.base.transition.is_some() {
                return None;
            }
            locate(frame.children.as_deref()?, Some(i))
        })
    })
}

impl EditorState {
    pub fn can_replace_layer_from_clipboard(&self, target: &NodeId) -> bool {
        resolve(self, target).is_some()
    }

    /// Replace only the clicked slot, in one history entry. The source ID
    /// is returned for Layers focus restoration, not for selection.
    pub fn replace_layer_from_clipboard(
        &mut self,
        target: &NodeId,
        allocator: &mut dyn IdAllocator,
    ) -> Result<Option<NodeId>, IdAllocError> {
        let Some(placement) = resolve(self, target) else {
            return Ok(None);
        };
        let source_id = NodeId::new(placement.source.id_str());
        let mut replacement = placement.source.clone();
        let (parent_slot, slot) = (placement.parent_slot, placement.slot);
        let [x, y] = placement.origin;
        let id = allocator.allocate(&mut self.collect_node_ids())?;
        let base = replacement.base_mut();
        base.id = id.as_str().to_owned();
        base.x = Some(x);
        base.y = Some(y);
        let before = self.snapshot_for_history();
        // Use the validated slot directly. A mutable recursive node search
        // would materialize empty child arrays on intervening rectangles.
        let roots = self.active_children_mut();
        let siblings = match parent_slot {
            Some(i) => match &mut roots[i] {
                PenNode::Frame(frame) => frame.children.as_deref_mut(),
                _ => None,
            },
            None => Some(roots.as_mut_slice()),
        };
        let Some(current) = siblings.and_then(|group| group.get_mut(slot)) else {
            return Ok(None);
        };
        *current = replacement;
        self.set_single_selection(id);
        self.history_push_past(before);
        Ok(Some(source_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id_allocator::SequentialIdAllocator;

    const FIXTURE: &str = include_str!("../../../docs/testing/fixtures/layer-paste-replace.op");

    fn ready() -> EditorState {
        let mut state = EditorState::from_document(serde_json::from_str(FIXTURE).unwrap());
        state.set_single_selection(NodeId::new("root-source"));
        assert!(state.copy_selected());
        state
    }

    #[test]
    fn clipboard_replace_refuses_out_of_scope_targets_and_keeps_redo() {
        let mut state = ready();
        let target = NodeId::new("root-target");
        state.set_single_selection(target.clone());
        let mut allocator = SequentialIdAllocator::new(7);
        assert!(state
            .replace_layer_from_clipboard(&target, &mut allocator)
            .unwrap()
            .is_some());
        assert!(state.undo());
        let before = state.doc.clone();
        let seq = allocator.next_counter();
        let count = state.history_push_count;

        for id in ["root-source", "replace-frame", "nested-target", "not-a-row"] {
            let id = NodeId::new(id);
            state.set_single_selection(id.clone());
            assert!(!state.can_replace_layer_from_clipboard(&id));
            assert_eq!(
                state.replace_layer_from_clipboard(&id, &mut allocator),
                Ok(None)
            );
        }
        state.set_single_selection(target.clone());
        state.toggle_selection(NodeId::new("root-neighbor"));
        assert_eq!(
            state.replace_layer_from_clipboard(&target, &mut allocator),
            Ok(None)
        );
        state.set_single_selection(target.clone());
        state.clipboard.push(state.clipboard[0].clone());
        assert_eq!(
            state.replace_layer_from_clipboard(&target, &mut allocator),
            Ok(None)
        );

        assert_eq!(allocator.next_counter(), seq);
        assert_eq!(state.doc, before);
        assert_eq!(state.history_push_count, count);
        assert!(state.history.can_redo());
    }

    #[test]
    fn clipboard_replace_allocator_failure_is_atomic() {
        let mut state = ready();
        let target = NodeId::new("root-target");
        state.set_single_selection(target.clone());
        let before = state.doc.clone();
        let clipboard = state.clipboard.clone();
        let mut exhausted = SequentialIdAllocator::new(u64::MAX);
        assert!(state.can_replace_layer_from_clipboard(&target));
        assert_eq!(
            state.replace_layer_from_clipboard(&target, &mut exhausted),
            Err(IdAllocError::CounterExhausted)
        );
        assert_eq!(state.doc, before);
        assert_eq!(state.clipboard, clipboard);
        assert_eq!(state.selection.set, vec![target]);
        assert!(!state.history.can_undo());
        assert!(!state.history.can_redo());
    }
}
