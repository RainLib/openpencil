use super::{direct_origin, set_for_component};
use crate::instance_override::apply_instance_override;
use crate::ref_resolve::instance_child_virtual_id;
use crate::{walkers, EditorState, NodeId, PenNodeExt};
use jian_ops_schema::node::{DescendantOverrides, PenNode, RefNode, TextContent};

/// Keep a large component's inline fields from pushing the entire inspector
/// off-screen. Rich / nested-component text keeps its separate semantics.
pub const MAX_INSTANCE_TEXT_FIELDS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantInstanceText {
    child_id: String,
    pub name: Option<String>,
    pub text: String,
}

/// Effective, editable plain-text content for the active origin's own text
/// descendants. Read the same authored override used by the render path.
pub fn instance_text_fields(reference: &RefNode, wrapper: &PenNode) -> Vec<VariantInstanceText> {
    fn collect(
        nodes: &[PenNode],
        overrides: Option<&DescendantOverrides>,
        fields: &mut Vec<VariantInstanceText>,
    ) {
        for node in nodes {
            if fields.len() == MAX_INSTANCE_TEXT_FIELDS {
                break;
            }
            match node {
                PenNode::Text(text) if text.base.locked != Some(true) => {
                    let override_content = overrides
                        .and_then(|patch| patch.get(node.id_str()))
                        .and_then(|patch| patch.get("content"));
                    let effective = match (&text.content, override_content) {
                        (_, Some(value)) => value.as_str(),
                        (TextContent::Plain(value), None) => Some(value.as_str()),
                        (TextContent::Styled(_), None) => None,
                    };
                    if let Some(value) = effective {
                        fields.push(VariantInstanceText {
                            child_id: node.id_str().to_owned(),
                            name: text.base.name.clone(),
                            text: value.to_owned(),
                        });
                    }
                }
                // A nested Ref has its own attachment/override owner.
                PenNode::Ref(_) => {}
                other => {
                    if let Some(children) = other.children() {
                        collect(children, overrides, fields);
                    }
                }
            }
        }
    }
    let mut fields = Vec::new();
    if let Some(children) = wrapper
        .children()
        .and_then(|children| direct_origin(children, &reference.target))
        .and_then(PenNodeExt::children)
    {
        collect(children, reference.descendants.as_ref(), &mut fields);
    }
    fields
}

impl EditorState {
    /// Edit the selected instance's plain-text field via the ordinary
    /// virtual-child write router. The origin is never mutated.
    pub fn set_variant_instance_text(&mut self, index: usize, value: &str) -> bool {
        if self.selection_count() != 1 || !self.is_editable(&self.selection.anchor) {
            return false;
        }
        let Some(PenNode::Ref(reference)) = self.selected_node() else {
            return false;
        };
        let Some((group, _)) = set_for_component(&self.doc, &reference.target) else {
            return false;
        };
        let fields = instance_text_fields(reference, group);
        let Some(field) = fields.get(index).filter(|field| field.text != value) else {
            return false;
        };
        let id = NodeId::new(instance_child_virtual_id(
            reference.base.id.as_str(),
            &field.child_id,
        ));
        let before = self.snapshot_for_history();
        let changed = apply_instance_override(self, &id, |state| {
            if let Some(PenNode::Text(text)) =
                walkers::find_node_mut(state.active_children_mut(), &id)
            {
                text.content = TextContent::Plain(value.to_owned());
            }
        })
        .is_some()
            && self.snapshot_for_history() != before;
        if changed {
            self.history_push_past(before);
        }
        changed
    }
}
