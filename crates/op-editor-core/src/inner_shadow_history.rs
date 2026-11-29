//! The inspector can follow only the exact Undo/Redo edge of a kind change.

use super::{live_owner, EffectInspectorKind, InnerShadowInspector, InspectorTarget};
use crate::history::EditorSnapshot;
use crate::{fills::node_effects, EditorState};

/// Transient metadata on a history entry, never serialized with the document.
/// Revisions bind the two ends even if a later snapshot looks identical.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EffectKindChange {
    target: InspectorTarget,
    before: (u64, EffectInspectorKind),
    after: (u64, EffectInspectorKind),
}

impl EffectKindChange {
    pub(super) fn new(
        owner: InnerShadowInspector,
        before: EffectInspectorKind,
        after: EffectInspectorKind,
        revision: u64,
    ) -> Self {
        Self {
            target: owner.target,
            before: (owner.revision, before),
            after: (revision, after),
        }
    }
}

pub(crate) fn history_index(state: &EditorState, destination: &EditorSnapshot) -> Option<usize> {
    let edge = destination.effect_kind_change.as_ref()?;
    let owner = live_owner(state)?;
    if owner.target != edge.target
        || destination.active_page_index != owner.target.page
        || destination.selection != state.selection
    {
        return None;
    }
    let (live_kind, destination_kind) = match (owner.revision, destination.revision) {
        (live, dest) if live == edge.after.0 && dest == edge.before.0 => {
            (edge.after.1, edge.before.1)
        }
        (live, dest) if live == edge.before.0 && dest == edge.after.0 => {
            (edge.before.1, edge.after.1)
        }
        _ => return None,
    };
    let live = node_effects(state.selected_node()?);
    let restored = node_effects(
        destination
            .doc
            .snapshot_find_node(owner.target.page, &owner.target.node)?,
    );
    let index = owner.target.index;
    (EffectInspectorKind::of(live.get(index)?) == live_kind
        && EffectInspectorKind::of(restored.get(index)?) == destination_kind
        && live.len() == restored.len()
        && live
            .iter()
            .zip(restored)
            .enumerate()
            .all(|(row, (a, b))| row == index || a == b))
    .then_some(index)
}
