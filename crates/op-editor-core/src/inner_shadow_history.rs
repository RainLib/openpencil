//! The inspector can follow only the exact Undo/Redo edge of an inspected edit.

use jian_ops_schema::style::{BlendMode, PenEffect};

use super::{live_owner, EffectInspectorKind, InnerShadowInspector, InspectorTarget};
use crate::history::EditorSnapshot;
use crate::{fills::node_effects, EditorState};

/// Transient metadata on a history entry, never serialized with the document.
/// Revisions bind the two ends even if a later snapshot looks identical.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EffectInspectorChange {
    target: InspectorTarget,
    revisions: [u64; 2],
    edit: EffectInspectorEdit,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum EffectInspectorEdit {
    Kind {
        from: EffectInspectorKind,
        to: EffectInspectorKind,
    },
    Blend {
        from: Option<BlendMode>,
        to: Option<BlendMode>,
    },
    Shader {
        close_on_redo: bool,
    },
}

impl EffectInspectorEdit {
    fn matches(&self, before: &PenEffect, after: &PenEffect) -> bool {
        match self {
            Self::Kind { from, to } => {
                EffectInspectorKind::of(before) == *from && EffectInspectorKind::of(after) == *to
            }
            Self::Blend { from, to } => {
                let (PenEffect::Shadow(before), PenEffect::Shadow(after)) = (before, after) else {
                    return false;
                };
                if &before.blend_mode != from || &after.blend_mode != to {
                    return false;
                }
                // Check the entire shadow, allowing only the annotated mode
                // to differ. Sparse and explicit Normal are distinct history.
                let mut expected = (*before).clone();
                expected.blend_mode.clone_from(to);
                &expected == after
            }
            Self::Shader { .. } => matches!((before, after),
                (PenEffect::Shader(before), PenEffect::Shader(after))
                    if before.visible == after.visible && before != after),
        }
    }
}

impl EffectInspectorChange {
    pub(super) fn new(
        owner: InnerShadowInspector,
        edit: EffectInspectorEdit,
        revision: u64,
    ) -> Self {
        Self {
            target: owner.target,
            revisions: [owner.revision, revision],
            edit,
        }
    }
}

pub(crate) fn history_index(state: &EditorState, destination: &EditorSnapshot) -> Option<usize> {
    let edge = destination.effect_inspector_change.as_ref()?;
    let owner = live_owner(state)?;
    if owner.target != edge.target
        || destination.active_page_index != owner.target.page
        || destination.selection != state.selection
    {
        return None;
    }
    let [before_revision, after_revision] = edge.revisions;
    let (live_revision, destination_revision) = (owner.revision, destination.revision);
    let undo = match (live_revision, destination_revision) {
        (live, dest) if live == after_revision && dest == before_revision => true,
        (live, dest) if live == before_revision && dest == after_revision => false,
        _ => return None,
    };
    if !undo
        && matches!(
            edge.edit,
            EffectInspectorEdit::Shader {
                close_on_redo: true
            }
        )
    {
        return None;
    }
    let live = node_effects(state.selected_node()?);
    let restored = node_effects(
        destination
            .doc
            .snapshot_find_node(owner.target.page, &owner.target.node)?,
    );
    let index = owner.target.index;
    let (current, destination) = (live.get(index)?, restored.get(index)?);
    let (before, after) = if undo {
        (destination, current)
    } else {
        (current, destination)
    };
    (edge.edit.matches(before, after)
        && live.len() == restored.len()
        && live
            .iter()
            .zip(restored)
            .enumerate()
            .all(|(row, (a, b))| row == index || a == b))
    .then_some(index)
}
