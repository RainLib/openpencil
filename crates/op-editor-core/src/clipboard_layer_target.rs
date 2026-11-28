//! Resolve Layers menu paste at activation against the live authored tree.

use super::layer_position;
use crate::{walkers, EditorState, NodeId, PenNodeExt};
use jian_ops_schema::node::PenNode;

pub(super) struct LayerPasteTarget {
    pub parent: Option<NodeId>,
    pub centred_origin: Option<[f64; 2]>,
}

struct UnlockedRow<'a> {
    node: &'a PenNode,
    siblings: &'a [PenNode],
    parent: Option<&'a PenNode>,
}

fn unlocked_row<'a>(
    children: &'a [PenNode],
    id: &NodeId,
    parent: Option<&'a PenNode>,
) -> Option<UnlockedRow<'a>> {
    for node in children {
        if node.base().locked == Some(true) {
            continue;
        }
        if node.id_str() == id.as_str() {
            return Some(UnlockedRow {
                node,
                siblings: children,
                parent,
            });
        }
        if let Some(found) = node
            .children()
            .and_then(|children| unlocked_row(children, id, Some(node)))
        {
            return Some(found);
        }
    }
    None
}

fn ordinary_shape(node: &PenNode) -> bool {
    matches!(node, PenNode::Rectangle(_) | PenNode::Ellipse(_))
}

fn matches_copy(live: &PenNode, copied: &PenNode) -> bool {
    live.id_str() == copied.id_str()
        && std::mem::discriminant(live) == std::mem::discriminant(copied)
}

pub(super) fn resolve(state: &EditorState, target: &NodeId) -> Option<LayerPasteTarget> {
    if state.selection_count() != 1 || !state.is_selected(target) {
        return None;
    }
    let [copied] = state.clipboard.as_slice() else {
        return None;
    };
    if !ordinary_shape(copied) {
        return None;
    }
    let roots = state.active_children();
    let row = unlocked_row(roots, target, None)?;
    // R45/R49 are still authoritative for the original sibling cohort.
    if ordinary_shape(row.node) && row.siblings.iter().any(|node| matches_copy(node, copied)) {
        return Some(LayerPasteTarget {
            parent: match row.parent {
                Some(parent) => Some(NodeId::new_opt(parent.id_str())?),
                None => None,
            },
            centred_origin: None,
        });
    }

    // A direct frame row resolves Into, while a leaf resolves to its
    // immediate parent. Only plain top-level frames have verified placement.
    let frame = match row.node {
        PenNode::Frame(_) if row.parent.is_none() => row.node,
        PenNode::Rectangle(_) if row.node.children().is_none_or(Vec::is_empty) => {
            let parent = row.parent?;
            roots.iter().find(|node| node.id_str() == parent.id_str())?
        }
        _ => return None,
    };
    let centred_origin = layer_position::centred_frame_origin(copied, frame)?;
    let source_id = NodeId::new_opt(copied.id_str())?;
    let (source_parent, index) = walkers::find_parent_and_index(roots, &source_id)?;
    let live = match source_parent.as_ref() {
        None => roots.get(index)?,
        Some(parent) if parent.as_str() != frame.id_str() => {
            let container = roots.iter().find(|node| node.id_str() == parent.as_str())?;
            layer_position::plain_frame_size(container)?;
            container.children()?.get(index)?
        }
        // Into the source's own frame row is not the cross-parent operation.
        _ => return None,
    };
    if !matches_copy(live, copied) {
        return None;
    }
    Some(LayerPasteTarget {
        parent: Some(NodeId::new_opt(frame.id_str())?),
        centred_origin: Some(centred_origin),
    })
}

#[cfg(test)]
#[path = "clipboard_layer_target_tests.rs"]
mod tests;
