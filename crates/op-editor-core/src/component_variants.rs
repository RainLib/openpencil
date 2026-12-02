//! Component variant metadata carried by an ordinary authored Group.
//!
//! Like the generator marker, the versioned descriptor uses the existing
//! `explain` extension slot on the wrapper. A linked instance is a canonical
//! Ref to its current variant, with normal descendant overrides. Readers
//! that do not know the descriptor still resolve, render and edit that Ref.

use crate::pen_node_ext::PenNodeExt;
use crate::walkers;
use crate::NodeId;
use jian_ops_schema::node::{DescendantOverrides, PenNode, RefNode};
use jian_ops_schema::PenDocument;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

mod edit;
mod links;
mod properties;
mod text;
pub(crate) use properties::clear_instance_choice;
pub use properties::VariantProperty;
pub use text::{instance_text_fields, VariantInstanceText, MAX_INSTANCE_TEXT_FIELDS};

const PREFIX: &str = "op:component-variants ";
const VERSION: u8 = 1;
const MAX_SPEC_BYTES: usize = 256 * 1024;
pub const MAX_VARIANT_AXES: usize = 6;
pub const MAX_AXIS_VALUES: usize = 8;
/// A member with this assignment matches all values on the property.
pub const ANY_VARIANT_VALUE: usize = 255;
const MAX_VARIANTS: usize = 64;
const MAX_LABEL_CHARS: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantAxis {
    pub name: String,
    pub values: Vec<String>,
}

/// A variant's coordinates in the property matrix, independent of layer order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentVariant {
    pub component_id: String,
    pub choices: Vec<usize>,
    /// Stable logical descendant id -> this origin's authored descendant id.
    /// The root is always paired and need not be listed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    links: BTreeMap<String, String>,
    /// Original authored template for a native draft clone. The Pen file
    /// only stores the resulting layers, not this temporary save hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    native_template: Option<String>,
}

impl ComponentVariant {
    pub fn native_template(&self) -> Option<&str> {
        self.native_template.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentVariantSet {
    version: u8,
    #[serde(default, skip_serializing_if = "is_false")]
    native_order: bool,
    pub axes: Vec<VariantAxis>,
    pub members: Vec<ComponentVariant>,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl ComponentVariantSet {
    /// Identify the authored wrapper without decoding the matrix on paint.
    pub fn has_marker(node: &PenNode) -> bool {
        matches!(node, PenNode::Group(group)
            if group.base.explain.as_deref().is_some_and(|value| value.starts_with(PREFIX)))
    }

    /// Pen files use authored rule order, including an earlier wildcard
    /// beating a later exact match. Do not change existing `.op` sets.
    pub fn from_native_axes(
        axes: Vec<VariantAxis>,
        members: Vec<(String, Vec<usize>)>,
    ) -> Option<Self> {
        let set = Self {
            version: VERSION,
            native_order: true,
            axes,
            members: members
                .into_iter()
                .map(|(component_id, choices)| ComponentVariant {
                    component_id,
                    choices,
                    links: BTreeMap::new(),
                    native_template: None,
                })
                .collect(),
        };
        set.validate()?;
        Some(set)
    }

    pub fn native_order(&self) -> bool {
        self.native_order
    }

    pub fn discard_native_templates(&mut self) {
        for member in &mut self.members {
            member.native_template = None;
        }
    }

    /// Decode a descriptor only on an authored group and expose surviving
    /// direct component children. A deleted/unlinked member cannot become a
    /// switch target, and a stale copy cannot point back into another set.
    pub fn from_group(node: &PenNode) -> Option<Self> {
        let PenNode::Group(group) = node else {
            return None;
        };
        let raw = group.base.explain.as_deref()?.strip_prefix(PREFIX)?;
        if raw.len() > MAX_SPEC_BYTES {
            return None;
        }
        let mut set: Self = serde_json::from_str(raw).ok()?;
        set.validate()?;
        let children = group.children.as_deref().unwrap_or_default();
        let native = set.native_order;
        set.members
            .retain(|member| variant_origin(children, &member.component_id, native).is_some());
        (!set.members.is_empty()).then_some(set)
    }

    pub fn member(&self, component_id: &str) -> Option<&ComponentVariant> {
        self.members
            .iter()
            .find(|member| member.component_id == component_id)
    }

    pub fn for_choices(&self, choices: &[usize]) -> Option<&ComponentVariant> {
        self.members.iter().find(|member| member.choices == choices)
    }

    pub fn default_member(&self) -> Option<&ComponentVariant> {
        let defaults = [0; MAX_VARIANT_AXES];
        self.matching(defaults.get(..self.axes.len())?)
            .or_else(|| (!self.native_order).then(|| self.members.first()).flatten())
    }

    /// Resolve a concrete selection against a sparse set. Native Pen uses
    /// first match, while canonical `.op` prefers the more specific rule.
    pub fn matching(&self, choices: &[usize]) -> Option<&ComponentVariant> {
        if choices.len() != self.axes.len()
            || choices
                .iter()
                .zip(&self.axes)
                .any(|(v, axis)| *v >= axis.values.len())
        {
            return None;
        }
        self.members
            .iter()
            .filter(|member| {
                member
                    .choices
                    .iter()
                    .zip(choices)
                    .all(|(a, b)| *a == ANY_VARIANT_VALUE || a == b)
            })
            .min_by_key(|member| {
                if self.native_order {
                    0
                } else {
                    member
                        .choices
                        .iter()
                        .filter(|v| **v == ANY_VARIANT_VALUE)
                        .count()
                }
            })
    }

    pub fn axis_target(
        &self,
        component_id: &str,
        axis: usize,
        value: usize,
    ) -> Option<&ComponentVariant> {
        if value >= self.axes.get(axis)?.values.len() {
            return None;
        }
        let mut choices = self
            .member(component_id)?
            .choices
            .iter()
            .map(|v| concrete(*v))
            .collect::<Vec<_>>();
        *choices.get_mut(axis)? = value;
        self.matching(&choices)
    }

    pub fn definition(&self) -> String {
        self.axes
            .iter()
            .map(|axis| format!("{}: {}", axis.name, axis.values.join(", ")))
            .collect::<Vec<_>>()
            .join(" | ")
    }

    pub fn member_label(&self, member: &ComponentVariant) -> String {
        self.axes
            .iter()
            .zip(&member.choices)
            .map(|(axis, value)| {
                format!(
                    "{}: {}",
                    axis.name,
                    axis.values.get(*value).map_or("Any", String::as_str)
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }

    fn validate(&self) -> Option<()> {
        if self.version != VERSION || self.members.is_empty() || self.members.len() > MAX_VARIANTS {
            return None;
        }
        variant_count(&self.axes)?;
        let mut ids = HashSet::new();
        for member in &self.members {
            NodeId::new_opt(&member.component_id)?;
            if let Some(template) = &member.native_template {
                if !self.native_order || template == &member.component_id {
                    return None;
                }
                NodeId::new_opt(template)?;
            }
            if !ids.insert(&member.component_id)
                || member.choices.len() != self.axes.len()
                || member
                    .choices
                    .iter()
                    .zip(&self.axes)
                    .any(|(index, axis)| *index != ANY_VARIANT_VALUE && *index >= axis.values.len())
                || member.links.values().collect::<HashSet<_>>().len() != member.links.len()
            {
                return None;
            }
        }
        Some(())
    }

    pub fn marker(&self) -> Option<String> {
        self.validate()?;
        let json = serde_json::to_string(self).ok()?;
        (json.len() <= MAX_SPEC_BYTES).then(|| format!("{PREFIX}{json}"))
    }
}

/// Return a variant set only when the ID is both in the descriptor and
/// still an actual direct reusable child of its owning group.
pub fn set_for_component<'a>(
    doc: &'a PenDocument,
    component_id: &str,
) -> Option<(&'a PenNode, ComponentVariantSet)> {
    fn in_forest<'a>(
        nodes: &'a [PenNode],
        component_id: &str,
    ) -> Option<(&'a PenNode, ComponentVariantSet)> {
        for node in nodes {
            let Some(children) = node.children() else {
                continue;
            };
            if children.iter().any(|child| child.id_str() == component_id) {
                if let Some(set) = ComponentVariantSet::from_group(node) {
                    if set.member(component_id).is_some() {
                        return Some((node, set));
                    }
                }
            }
            if let Some(found) = in_forest(children, component_id) {
                return Some(found);
            }
        }
        None
    }
    doc.pages
        .iter()
        .flatten()
        .find_map(|page| in_forest(&page.children, component_id))
        .or_else(|| in_forest(&doc.children, component_id))
}

pub(crate) fn remap_variant_overrides(
    doc: &PenDocument,
    reference: &RefNode,
    target: &str,
) -> Option<DescendantOverrides> {
    let overrides = reference.descendants.as_ref()?;
    let (wrapper, set) = set_for_component(doc, &reference.target)?;
    if set.native_order {
        // Native descendants are authored against actual source IDs. Keep
        // entries for inactive rules rather than guessing equivalent layers.
        return None;
    }
    let from = set.member(&reference.target)?;
    let to = set.member(target)?;
    let siblings = wrapper.children()?;
    let origin = |member: &ComponentVariant| direct_origin(siblings, &member.component_id);
    let mut next = overrides.clone();
    links::move_override(&mut next, &from.component_id, &to.component_id);
    let to_origin = origin(to)?;
    for (role, to_id) in &to.links {
        let Some(to_node) = descendant_by_id(to_origin, to_id) else {
            continue;
        };
        // Prefer the actively edited counterpart. If the active variant
        // lacks this role, use the dormant override retained under another
        // member's ID. Never send an override to a different node kind.
        let from_id = std::iter::once(from)
            .chain(set.members.iter().filter(|m| *m != from && *m != to))
            .filter_map(|member| {
                let id = member.links.get(role)?;
                let node = descendant_by_id(origin(member)?, id)?;
                (next.contains_key(id) && links::same_kind(node, to_node)).then_some(id)
            })
            .next();
        if let Some(from_id) = from_id {
            if from.links.get(role) == Some(from_id) || !next.contains_key(to_id) {
                links::move_override(&mut next, from_id, to_id);
            }
        }
    }
    Some(next)
}

fn descendant_by_id<'a>(node: &'a PenNode, id: &str) -> Option<&'a PenNode> {
    walkers::find_node(node.children()?, &NodeId::new_opt(id)?)
}

fn direct_origin<'a>(children: &'a [PenNode], id: &str) -> Option<&'a PenNode> {
    variant_origin(children, id, false)
}

fn variant_origin<'a>(children: &'a [PenNode], id: &str, native: bool) -> Option<&'a PenNode> {
    children.iter().find(|node| {
        node.id_str() == id
            && match node {
                PenNode::Frame(frame) => frame.reusable == Some(true),
                _ => native,
            }
    })
}

fn is_label(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.chars().count() <= MAX_LABEL_CHARS
        && !s.chars().any(char::is_control)
}

fn concrete(index: usize) -> usize {
    if index == ANY_VARIANT_VALUE {
        0
    } else {
        index
    }
}

fn variant_count(axes: &[VariantAxis]) -> Option<usize> {
    if axes.is_empty() || axes.len() > MAX_VARIANT_AXES {
        return None;
    }
    let mut names = BTreeSet::new();
    let mut total = 1;
    for axis in axes {
        if !is_label(&axis.name)
            || !names.insert(axis.name.to_lowercase())
            || axis.values.is_empty()
            || axis.values.len() > MAX_AXIS_VALUES
        {
            return None;
        }
        let mut values = BTreeSet::new();
        if axis
            .values
            .iter()
            .any(|value| !is_label(value) || !values.insert(value.to_lowercase()))
        {
            return None;
        }
        total *= axis.values.len();
    }
    Some(total)
}

fn parse_axes(input: &str) -> Option<Vec<VariantAxis>> {
    let axes = input
        .split('|')
        .map(|part| {
            let (name, values) = part.split_once(':')?;
            Some(VariantAxis {
                name: name.trim().to_owned(),
                values: values.split(',').map(|v| v.trim().to_owned()).collect(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (variant_count(&axes)? <= MAX_VARIANTS).then_some(axes)
}

fn combinations(axes: &[VariantAxis]) -> Vec<Vec<usize>> {
    axes.iter().fold(vec![Vec::new()], |prefixes, axis| {
        prefixes
            .into_iter()
            .flat_map(|prefix| {
                (0..axis.values.len()).map(move |index| {
                    let mut choice = prefix.clone();
                    choice.push(index);
                    choice
                })
            })
            .collect()
    })
}

#[cfg(test)]
mod tests;
