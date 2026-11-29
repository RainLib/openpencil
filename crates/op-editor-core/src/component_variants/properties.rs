//! Visual editing of sparse variant properties and persistent instance values.

use super::*;
use crate::EditorState;

const INSTANCE_MARKER: &str = "op:variant-choice ";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VariantProperty {
    Axis(usize),
    Value(usize, usize),
}

impl ComponentVariantSet {
    /// Persist a native instance's requested choice even if it resolved to
    /// a member with wildcard axes.
    pub fn native_instance_marker(
        explain: Option<&str>,
        resolved: &ComponentVariant,
        chosen: &[usize],
    ) -> Option<String> {
        instance_marker(explain, resolved, chosen)
    }

    /// The concrete values chosen on an instance, independent of the rule
    /// that happened to resolve it. Exact legacy references require no marker.
    pub fn instance_values(&self, reference: &RefNode) -> Option<Vec<usize>> {
        let member = self.member(&reference.target)?;
        let (stored, _) = decode_marker(reference.base.explain.as_deref());
        Some(
            self.axes
                .iter()
                .enumerate()
                .map(|(axis, def)| {
                    stored
                        .and_then(|raw| raw.as_bytes().get(axis))
                        .map(|v| usize::from(v - b'0'))
                        .filter(|v| *v < def.values.len())
                        .unwrap_or_else(|| concrete(member.choices[axis]))
                })
                .collect(),
        )
    }
}

fn decode_marker(explain: Option<&str>) -> (Option<&str>, Option<&str>) {
    if let Some(raw) = explain.and_then(|s| s.strip_prefix(INSTANCE_MARKER)) {
        let (choices, preserved) = raw
            .split_once('\n')
            .map_or((raw, None), |(a, b)| (a, Some(b)));
        if !choices.is_empty()
            && choices.len() <= MAX_VARIANT_AXES
            && choices.bytes().all(|b| (b'0'..b'8').contains(&b))
        {
            return (Some(choices), preserved);
        }
    }
    (None, explain)
}

fn instance_marker(
    explain: Option<&str>,
    resolved: &ComponentVariant,
    chosen: &[usize],
) -> Option<String> {
    let (_, previous) = decode_marker(explain);
    if chosen
        .iter()
        .copied()
        .eq(resolved.choices.iter().map(|v| concrete(*v)))
    {
        return previous.map(str::to_owned);
    }
    let mut marker = INSTANCE_MARKER.to_owned();
    marker.extend(chosen.iter().map(|v| char::from(b'0' + *v as u8)));
    if let Some(previous) = previous {
        marker.push('\n');
        marker.push_str(previous);
    }
    Some(marker)
}

pub(crate) fn clear_instance_choice(reference: &mut RefNode) {
    if let (Some(_), previous) = decode_marker(reference.base.explain.as_deref()) {
        reference.base.explain = previous.map(str::to_owned);
    }
}

fn short_name<'a>(prefix: &str, used: impl Iterator<Item = &'a String> + Clone) -> String {
    if !used.clone().any(|v| v.eq_ignore_ascii_case(prefix)) {
        return prefix.to_owned();
    }
    let mut index = 2;
    loop {
        let name = format!("{prefix}-{index}");
        if !used.clone().any(|v| v.eq_ignore_ascii_case(&name)) {
            return name;
        }
        index += 1;
    }
}

struct RefUpdate {
    target: String,
    explain: Option<String>,
    descendants: Option<DescendantOverrides>,
}

fn apply_ref_update(reference: &mut RefNode, update: RefUpdate) {
    reference.target = update.target;
    reference.base.explain = update.explain;
    if let Some(descendants) = update.descendants {
        reference.descendants = Some(descendants);
    }
}

fn renamed(member: Option<usize>, removed: usize) -> usize {
    match member {
        Some(v) if v < removed => v,
        Some(v) if v > removed && v != ANY_VARIANT_VALUE => v - 1,
        _ => ANY_VARIANT_VALUE,
    }
}

#[derive(Clone, Copy)]
enum Refresh {
    Rules,
    RemoveAxis(usize),
    RemoveValue(usize, usize),
}

impl Refresh {
    fn adjust(self, selection: &mut Vec<usize>) {
        match self {
            Self::Rules => {}
            Self::RemoveAxis(axis) => {
                selection.remove(axis);
            }
            Self::RemoveValue(axis, value) => {
                selection[axis] = concrete(renamed(Some(selection[axis]), value))
            }
        }
    }
}

impl EditorState {
    pub fn add_variant_property(&mut self) -> bool {
        self.edit_variant_properties(None, |set| {
            if set.axes.len() >= MAX_VARIANT_AXES {
                return None;
            }
            set.axes.push(VariantAxis {
                name: short_name("property", set.axes.iter().map(|a| &a.name)),
                values: vec!["value".into()],
            });
            for member in &mut set.members {
                member.choices.push(ANY_VARIANT_VALUE);
            }
            Some(())
        })
    }

    pub fn add_variant_value(&mut self, axis: usize) -> bool {
        self.edit_variant_properties(None, |set| {
            let axis = set.axes.get_mut(axis)?;
            if axis.values.len() >= MAX_AXIS_VALUES {
                return None;
            }
            axis.values.push(short_name("value", axis.values.iter()));
            Some(())
        })
    }

    pub fn rename_variant_property(&mut self, property: VariantProperty, label: &str) -> bool {
        let label = label.trim();
        if !is_label(label) {
            return false;
        }
        self.edit_variant_properties(None, |set| {
            let field = match property {
                VariantProperty::Axis(axis) => &mut set.axes.get_mut(axis)?.name,
                VariantProperty::Value(axis, index) => {
                    set.axes.get_mut(axis)?.values.get_mut(index)?
                }
            };
            if field == label {
                return None;
            }
            label.clone_into(field);
            Some(())
        })
    }

    pub fn remove_variant_property(&mut self, property: VariantProperty) -> bool {
        let refresh = match property {
            VariantProperty::Axis(axis) => Refresh::RemoveAxis(axis),
            VariantProperty::Value(axis, value) => Refresh::RemoveValue(axis, value),
        };
        self.edit_variant_properties(Some(refresh), |set| {
            match property {
                VariantProperty::Axis(axis) if set.axes.len() > 1 && axis < set.axes.len() => {
                    set.axes.remove(axis);
                    for member in &mut set.members {
                        member.choices.remove(axis);
                    }
                }
                VariantProperty::Value(axis, value) => {
                    let values = &mut set.axes.get_mut(axis)?.values;
                    if values.len() < 2 || value >= values.len() {
                        return None;
                    }
                    values.remove(value);
                    for member in &mut set.members {
                        member.choices[axis] = renamed(Some(member.choices[axis]), value);
                    }
                }
                _ => return None,
            }
            Some(())
        })
    }

    pub fn set_origin_variant_axis(&mut self, axis: usize, value: usize) -> bool {
        let id = self.selection.anchor.clone();
        if self.selection_count() != 1 || !self.is_editable(&id) {
            return false;
        }
        let Some((group, old)) = set_for_component(&self.doc, id.as_str()) else {
            return false;
        };
        let group = NodeId::new(group.id_str());
        let mut next = old.clone();
        let Some(def) = next.axes.get(axis) else {
            return false;
        };
        if value != ANY_VARIANT_VALUE && value >= def.values.len() {
            return false;
        }
        let Some(member) = next
            .members
            .iter_mut()
            .find(|m| m.component_id == id.as_str())
        else {
            return false;
        };
        if member.choices[axis] == value {
            return false;
        }
        member.choices[axis] = value;
        self.commit_variant_properties(&group, &old, &next, Some(Refresh::Rules))
    }

    pub fn set_instance_variant_axis(&mut self, axis: usize, value: usize) -> bool {
        let id = self.selection.anchor.clone();
        if self.selection_count() != 1 || !self.is_editable(&id) {
            return false;
        }
        let Some(PenNode::Ref(reference)) = self.selected_node() else {
            return false;
        };
        let Some((_, set)) = set_for_component(&self.doc, &reference.target) else {
            return false;
        };
        let Some(mut choices) = set.instance_values(reference) else {
            return false;
        };
        let Some(chosen) = choices.get_mut(axis) else {
            return false;
        };
        if *chosen == value {
            return false;
        }
        *chosen = value;
        let Some(target) = set.matching(&choices) else {
            return false;
        };
        let Some(update) = self.prepare_variant_ref_update(reference, target, &choices) else {
            return false;
        };
        let before = self.snapshot_for_history();
        let Some(PenNode::Ref(reference)) = walkers::find_node_mut(self.active_children_mut(), &id)
        else {
            return false;
        };
        apply_ref_update(reference, update);
        self.history_push_past(before);
        true
    }

    fn edit_variant_properties(
        &mut self,
        refresh: Option<Refresh>,
        edit: impl FnOnce(&mut ComponentVariantSet) -> Option<()>,
    ) -> bool {
        let id = self.selection.anchor.clone();
        if self.selection_count() != 1 {
            return false;
        }
        let Some(old) = self
            .selected_node()
            .and_then(ComponentVariantSet::from_group)
        else {
            return false;
        };
        let mut next = old.clone();
        if edit(&mut next).is_none() {
            return false;
        }
        self.commit_variant_properties(&id, &old, &next, refresh)
    }

    fn prepare_variant_ref_update(
        &self,
        reference: &RefNode,
        winner: &ComponentVariant,
        choices: &[usize],
    ) -> Option<RefUpdate> {
        let explain = instance_marker(reference.base.explain.as_deref(), winner, choices);
        let moved = reference.target != winner.component_id;
        if !moved && reference.base.explain == explain {
            return None;
        }
        Some(RefUpdate {
            target: winner.component_id.clone(),
            explain,
            descendants: moved
                .then(|| remap_variant_overrides(&self.doc, reference, &winner.component_id))
                .flatten(),
        })
    }

    fn commit_variant_properties(
        &mut self,
        id: &NodeId,
        old: &ComponentVariantSet,
        next: &ComponentVariantSet,
        refresh: Option<Refresh>,
    ) -> bool {
        if !self.is_editable(id) {
            return false;
        }
        let Some(marker) = next.marker() else {
            return false;
        };
        let mut refs = BTreeMap::new();
        if let Some(refresh) = refresh {
            let mut visit = |node: &PenNode| {
                let PenNode::Ref(reference) = node else {
                    return;
                };
                let Some(mut selection) = old.instance_values(reference) else {
                    return;
                };
                refresh.adjust(&mut selection);
                let Some(winner) = next.matching(&selection) else {
                    return;
                };
                if let Some(update) = self.prepare_variant_ref_update(reference, winner, &selection)
                {
                    refs.insert(reference.base.id.clone(), update);
                }
            };
            walk_document(&self.doc, &mut visit);
        }
        let before = self.snapshot_for_history();
        let Some(PenNode::Group(group)) = walkers::find_node_mut(self.active_children_mut(), id)
        else {
            return false;
        };
        group.base.explain = Some(marker);
        if !refs.is_empty() {
            for children in self
                .doc
                .pages
                .iter_mut()
                .flatten()
                .map(|page| &mut page.children)
                .chain(std::iter::once(&mut self.doc.children))
            {
                update_refs(children, &mut refs);
            }
        }
        self.history_push_past(before);
        true
    }
}

fn walk_document(document: &PenDocument, visit: &mut impl FnMut(&PenNode)) {
    fn walk(children: &[PenNode], visit: &mut impl FnMut(&PenNode)) {
        for node in children {
            visit(node);
            if let Some(children) = node.children() {
                walk(children, visit);
            }
        }
    }
    for children in document
        .pages
        .iter()
        .flatten()
        .map(|page| &page.children)
        .chain(std::iter::once(&document.children))
    {
        walk(children, visit);
    }
}

fn update_refs(nodes: &mut [PenNode], updates: &mut BTreeMap<String, RefUpdate>) {
    for node in nodes {
        if let PenNode::Ref(reference) = node {
            if let Some(update) = updates.remove(&reference.base.id) {
                apply_ref_update(reference, update);
            }
        }
        // A traversal must not turn an omitted child list into a new
        // authored empty list (notably on a plain Ref).
        if node.children().is_some() {
            let children = node.children_mut().expect("existing child list");
            update_refs(children, updates);
        }
    }
}
