//! Edit existing Pen variant rules and instances without rebuilding the file.

use std::collections::{HashMap, HashSet};

use jian_ops_schema::node::PenNode;
use jian_ops_schema::PenDocument;
use op_editor_core::component_variants::{set_for_component, ComponentVariantSet};
use op_editor_core::PenNodeExt;
use serde_json::{Map, Value};

use super::{string, variant_text, EditOutput, LinkedPenDocument, LinkedPenEditError};

pub(in crate::payload::linked_pen) enum NativeVariantEdit<'a> {
    Instance(NativeReference<'a>),
    Reusable {
        id: &'a str,
        is_set: bool,
        rules: Value,
    },
}

pub(in crate::payload::linked_pen) struct NativeReference<'a> {
    id: &'a str,
    set_id: &'a str,
    choice: Option<Value>,
    required_axes: Vec<String>,
    normalize_choice_only: bool,
    position: Option<(f64, f64)>,
    name: Option<&'a str>,
    text: variant_text::TextEdits<'a>,
}

impl<'a> NativeVariantEdit<'a> {
    fn id(&self) -> &'a str {
        match self {
            Self::Instance(edit) => edit.id,
            Self::Reusable { id, .. } => id,
        }
    }
}

fn axes(set: &ComponentVariantSet) -> Value {
    Value::Object(
        set.axes
            .iter()
            .map(|axis| (axis.name.clone(), axis.values.clone().into()))
            .collect(),
    )
}

fn selection(set: &ComponentVariantSet, choices: &[usize], use_defaults: bool) -> Value {
    Value::Object(selected_axes(set, choices, use_defaults))
}

pub(super) fn selected_axes(
    set: &ComponentVariantSet,
    choices: &[usize],
    use_defaults: bool,
) -> Map<String, Value> {
    set.axes
        .iter()
        .zip(choices)
        .filter_map(|(axis, &index)| {
            if !use_defaults && index == 0 {
                return None;
            }
            Some((axis.name.clone(), axis.values.get(index)?.clone().into()))
        })
        .collect()
}

fn forests(doc: &PenDocument) -> impl Iterator<Item = &PenNode> {
    doc.pages
        .iter()
        .flatten()
        .flat_map(|p| &p.children)
        .chain(&doc.children)
}

fn by_id(doc: &PenDocument) -> HashMap<&str, &PenNode> {
    let mut pending: Vec<_> = forests(doc).collect();
    let mut nodes = HashMap::new();
    while let Some(node) = pending.pop() {
        nodes.insert(node.id_str(), node);
        if !matches!(node, PenNode::Ref(_)) {
            pending.extend(node.children().into_iter().flatten());
        }
    }
    nodes
}

/// Restore only equivalent canonical markers before comparing the
/// reloaded document. Native files omit default picks and clone hints.
pub(in crate::payload::linked_pen) fn align_authoring_markers(
    reloaded: &mut PenDocument,
    live: &PenDocument,
) {
    fn align(layers: &mut [PenNode], nodes: &HashMap<&str, &PenNode>, doc: &PenDocument) {
        for layer in layers {
            if let PenNode::Ref(opened) = layer {
                let Some(PenNode::Ref(current)) = nodes.get(opened.base.id.as_str()).copied()
                else {
                    continue;
                };
                if opened.target != current.target || opened.base.explain == current.base.explain {
                    continue;
                }
                let Some((_, set)) = set_for_component(doc, &current.target) else {
                    continue;
                };
                if !set.native_order() {
                    continue;
                }
                let (Some(member), Some(values)) =
                    (set.member(&current.target), set.instance_values(current))
                else {
                    continue;
                };
                if set.instance_values(opened).as_ref() != Some(&values) {
                    continue;
                }
                let marker = |reference: &jian_ops_schema::node::RefNode| {
                    ComponentVariantSet::native_instance_marker(
                        reference.base.explain.as_deref(),
                        member,
                        &values,
                    )
                };
                if marker(opened) == marker(current) {
                    opened.base.explain.clone_from(&current.base.explain);
                }
            } else if layer.children().is_some() {
                if let (Some(current), Some(mut opened)) = (
                    nodes.get(layer.id_str()),
                    ComponentVariantSet::from_group(layer)
                        .filter(ComponentVariantSet::native_order),
                ) {
                    if let Some(mut live) = ComponentVariantSet::from_group(current) {
                        opened.discard_native_templates();
                        live.discard_native_templates();
                        if opened == live {
                            layer.base_mut().explain.clone_from(&current.base().explain);
                        }
                    }
                }
                let children = layer.children_mut().expect("existing child list");
                align(children, nodes, doc);
            }
        }
    }
    let nodes = by_id(live);
    align(&mut reloaded.children, &nodes, live);
    for page in reloaded.pages.iter_mut().flatten() {
        align(&mut page.children, &nodes, live);
    }
}

fn changed_rules<'a>(
    old: &ComponentVariantSet,
    next: &ComponentVariantSet,
    group: &'a PenNode,
    edits: &mut Vec<NativeVariantEdit<'a>>,
) -> bool {
    if !next.native_order()
        || old.members.len() > next.members.len()
        || !old.members.iter().map(|m| &m.component_id).eq(next
            .members
            .iter()
            .take(old.members.len())
            .map(|m| &m.component_id))
        || next.members[old.members.len()..]
            .iter()
            .any(|m| m.native_template().is_none())
    {
        return false;
    }
    if old.axes != next.axes {
        edits.push(NativeVariantEdit::Reusable {
            id: group.id_str(),
            is_set: true,
            rules: axes(next),
        });
    }
    if let Some(children) = group.children() {
        for child in children {
            let id = child.id_str();
            if let (Some(before), Some(after)) = (old.member(id), next.member(id)) {
                let rules = selection(next, &after.choices, true);
                if selection(old, &before.choices, true) != rules {
                    edits.push(NativeVariantEdit::Reusable {
                        id,
                        is_set: false,
                        rules,
                    });
                }
            }
        }
    }
    true
}

pub(in crate::payload::linked_pen) fn reconcile<'a>(
    opening: &mut PenDocument,
    live: &'a PenDocument,
) -> Vec<NativeVariantEdit<'a>> {
    let original = by_id(opening)
        .into_iter()
        .filter_map(|(id, node)| {
            let set =
                ComponentVariantSet::from_group(node).filter(ComponentVariantSet::native_order)?;
            Some((id.to_owned(), set))
        })
        .collect::<HashMap<_, _>>();
    let nodes = by_id(live);
    let rule_changes = original
        .iter()
        .filter_map(|(id, old)| {
            let next = ComponentVariantSet::from_group(nodes.get(id.as_str())?)?;
            (*old != next).then_some(id.as_str())
        })
        .collect::<HashSet<_>>();

    fn patch<'a>(
        layers: &mut [PenNode],
        nodes: &HashMap<&str, &'a PenNode>,
        original: &HashMap<String, ComponentVariantSet>,
        rule_changes: &HashSet<&str>,
        live: &'a PenDocument,
        edits: &mut Vec<NativeVariantEdit<'a>>,
    ) {
        for layer in layers {
            if let PenNode::Ref(was) = layer {
                let Some(PenNode::Ref(now)) = nodes.get(was.base.id.as_str()).copied() else {
                    continue;
                };
                let choice = was.target != now.target || was.base.explain != now.base.explain;
                let move_ref = (was.base.x, was.base.y) != (now.base.x, now.base.y);
                let rename = was.base.name != now.base.name;
                let edit_text = was.descendants != now.descendants;
                if !choice && !move_ref && !rename && !edit_text && rule_changes.is_empty() {
                    continue;
                }
                let Some((group, set)) = set_for_component(live, &now.target) else {
                    continue;
                };
                if !set.native_order() {
                    continue;
                }
                let Some(text) = variant_text::changes(
                    was.descendants.as_ref(),
                    now.descendants.as_ref(),
                    group,
                    &set,
                ) else {
                    continue;
                };
                let Some(selected) = set.instance_values(now) else {
                    continue;
                };
                if set
                    .matching(&selected)
                    .is_none_or(|member| member.component_id != now.target)
                {
                    continue;
                }
                let old = original.get(group.id_str());
                let changed_schema = old.is_some_and(|old| old.axes != set.axes);
                let choice = choice
                    || changed_schema
                        && old
                            .and_then(|old| {
                                old.instance_values(was)
                                    .map(|chosen| selection(old, &chosen, false))
                            })
                            .is_some_and(|before| before != selection(&set, &selected, false));
                if !choice && !move_ref && !rename && !edit_text && !changed_schema {
                    continue;
                }
                let position = if move_ref {
                    now.base.x.zip(now.base.y)
                } else {
                    None
                };
                let name = if rename {
                    now.base.name.as_deref()
                } else {
                    None
                };
                if (move_ref && position.is_none()) || (rename && name.is_none()) {
                    continue;
                }
                let values = (choice || changed_schema).then(|| selection(&set, &selected, true));
                let required_axes = set
                    .axes
                    .iter()
                    .zip(&selected)
                    .filter(|(_, index)| **index != 0)
                    .map(|(axis, _)| axis.name.clone())
                    .collect();
                edits.push(NativeVariantEdit::Instance(NativeReference {
                    id: &now.base.id,
                    set_id: group.id_str(),
                    choice: values,
                    required_axes,
                    normalize_choice_only: !choice,
                    position,
                    name,
                    text,
                }));
                was.target.clone_from(&now.target);
                was.base.explain.clone_from(&now.base.explain);
                was.base.x = now.base.x;
                was.base.y = now.base.y;
                was.base.name.clone_from(&now.base.name);
                was.descendants.clone_from(&now.descendants);
            } else {
                let id = layer.id_str();
                if rule_changes.contains(id) {
                    if let (Some(old), Some(&now)) = (original.get(id), nodes.get(id)) {
                        if ComponentVariantSet::from_group(now)
                            .is_some_and(|set| changed_rules(old, &set, now, edits))
                        {
                            layer.base_mut().explain.clone_from(&now.base().explain);
                        }
                    }
                }
                if layer.children().is_some() {
                    let children = layer.children_mut().expect("existing child list");
                    patch(children, nodes, original, rule_changes, live, edits);
                }
            }
        }
    }
    let mut edits = Vec::new();
    patch(
        &mut opening.children,
        &nodes,
        &original,
        &rule_changes,
        live,
        &mut edits,
    );
    for page in opening.pages.iter_mut().flatten() {
        patch(
            &mut page.children,
            &nodes,
            &original,
            &rule_changes,
            live,
            &mut edits,
        );
    }
    edits
}

impl LinkedPenDocument<'_> {
    pub(in crate::payload::linked_pen) fn apply_native_variant_edits(
        &self,
        edits: &[NativeVariantEdit<'_>],
    ) -> Result<Vec<u8>, LinkedPenEditError> {
        let layers = self.find_layers(
            edits
                .iter()
                .map(NativeVariantEdit::id)
                .collect::<HashSet<_>>(),
        )?;
        let mut output = EditOutput::new(self.authored);
        for edit in edits {
            let layer = layers[edit.id()];
            let anchor = layer.id.expect("matched authored ID");
            let edit = match edit {
                NativeVariantEdit::Instance(edit) => edit,
                NativeVariantEdit::Reusable { id, is_set, rules } => {
                    let allowed = if *is_set {
                        string(layer.kind).as_deref() == Some("variants")
                    } else {
                        layer
                            .reusable
                            .is_some_and(|raw| raw.get().starts_with('{') || raw.get() == "true")
                    };
                    if !allowed {
                        return Err(LinkedPenEditError::UnsupportedProperty {
                            id: (*id).into(),
                            key: "reusable",
                        });
                    }
                    output.set::<Value, _>(id, anchor, "reusable", layer.reusable, rules)?;
                    continue;
                }
            };
            let old_choice = layer
                .variant
                .and_then(|raw| serde_json::from_str::<Value>(raw.get()).ok());
            let choice = edit
                .choice
                .as_ref()
                .and_then(Value::as_object)
                .and_then(|expected| {
                    let previous = old_choice.as_ref().and_then(Value::as_object);
                    if edit.normalize_choice_only
                        && previous.is_none_or(|fields| {
                            fields
                                .iter()
                                .all(|(name, value)| expected.get(name) == Some(value))
                        })
                    {
                        return None;
                    }
                    // An omitted default remains omitted. For an existing
                    // explicit axis keep writing it, even if it now uses default.
                    Some(Value::Object(
                        expected
                            .iter()
                            .filter(|(name, _)| {
                                previous.is_some_and(|raw| raw.contains_key(name.as_str()))
                                    || edit.required_axes.contains(name)
                            })
                            .map(|(name, value)| (name.clone(), value.clone()))
                            .collect(),
                    ))
                });
            if choice.is_none()
                && edit.position.is_none()
                && edit.name.is_none()
                && edit.text.is_empty()
            {
                continue;
            }
            let actual = string(layer.target).unwrap_or_default();
            if string(layer.kind).as_deref() != Some("ref") || actual != edit.set_id {
                return Err(LinkedPenEditError::TargetChanged {
                    id: edit.id.into(),
                    expected: edit.set_id.into(),
                    actual,
                });
            }
            if let Some(choice) = &choice {
                output.set::<Value, _>(edit.id, anchor, "variant", layer.variant, choice)?;
            }
            if let Some((x, y)) = edit.position {
                if !x.is_finite() || !y.is_finite() {
                    return Err(LinkedPenEditError::InvalidPosition { id: edit.id.into() });
                }
                output.set::<f64, _>(edit.id, anchor, "x", layer.x, &x)?;
                output.set::<f64, _>(edit.id, anchor, "y", layer.y, &y)?;
            }
            if let Some(name) = edit.name {
                output.set_text(edit.id, anchor, "name", layer.name, name)?;
            }
            variant_text::splice(&mut output, edit.id, layer, &edit.text)?;
        }
        Ok(output.finish()?.into_owned())
    }
}
