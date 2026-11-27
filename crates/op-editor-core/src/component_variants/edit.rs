use super::*;
use crate::id_allocator::{IdAllocator, SequentialIdAllocator};
use crate::pen_node_ext::make_group;
use crate::EditorState;
use jian_ops_schema::node::{LayoutMode, PenNodeBase};

const GAP: f64 = 24.0;

impl EditorState {
    /// Find a common parent for reusable, editable Frames, in layer
    /// order. Existing members cannot be moved into a second set.
    fn variant_candidates(&self) -> Option<(Option<NodeId>, Vec<(usize, NodeId)>)> {
        let ids = &self.selection.set;
        if ids.is_empty() || ids.len() > MAX_AXIS_VALUES {
            return None;
        }
        let children = self.active_children();
        let (parent, _) = walkers::find_parent_and_index(children, ids.first()?)?;
        let siblings = siblings(children, parent.as_ref())?;
        if parent.as_ref().is_some_and(|id| {
            walkers::find_node(children, id).is_some_and(|node| {
                matches!(node, PenNode::Ref(_)) || ComponentVariantSet::from_group(node).is_some()
            }) || !self.is_editable(id)
        }) {
            return None;
        }
        let mut selected = Vec::with_capacity(ids.len());
        for id in ids {
            let origin = direct_origin(siblings, id.as_str())?;
            if !self.is_editable(id) {
                return None;
            }
            let index = siblings
                .iter()
                .position(|node| node.id_str() == origin.id_str())?;
            selected.push((index, id.clone()));
        }
        selected.sort_by_key(|(index, _)| *index);
        Some((parent, selected))
    }

    pub fn can_create_component_variant_set(&self) -> bool {
        self.variant_candidates().is_some()
    }

    /// Group the current sibling origins in one undoable action.
    /// A single origin gains a second, real reusable origin with
    /// fresh descendant IDs. Existing references keep their targets.
    pub fn create_component_variant_set(&mut self) -> Option<NodeId> {
        let (parent, selected) = self.variant_candidates()?;
        let first_index = selected.first()?.0;
        let children = self.active_children();
        let siblings = siblings(children, parent.as_ref())?;
        let mut origins: Vec<_> = selected.iter().map(|(i, _)| siblings[*i].clone()).collect();
        let label = origins[0]
            .base()
            .name
            .as_deref()
            .unwrap_or("Component")
            .to_owned();
        let mut taken = self.collect_node_ids();
        let mut allocator = SequentialIdAllocator::for_document(&self.doc, 1).ok()?;
        let group_id = allocator.allocate(&mut taken).ok()?;
        let mut names = vec!["Default".to_owned()];
        for n in 2..=origins.len().max(2) {
            names.push(if n == 2 {
                "Alternate".to_owned()
            } else {
                format!("Variant {n}")
            });
        }
        let mut set = ComponentVariantSet {
            version: VERSION,
            axes: vec![VariantAxis {
                name: "Variant".into(),
                values: names,
            }],
            members: origins
                .iter()
                .enumerate()
                .map(|(i, member)| ComponentVariant {
                    component_id: member.id_str().into(),
                    choices: vec![i],
                    links: links::authored_links(&origins[0], member),
                })
                .collect(),
        };
        let flow = parent
            .as_ref()
            .and_then(|id| walkers::find_node(children, id))
            .is_some_and(PenNodeExt::is_auto_layout_container);
        let (x, y) = if flow {
            (0.0, 0.0)
        } else {
            let min = |read: fn(&PenNodeBase) -> Option<f64>| {
                origins
                    .iter()
                    .map(|n| read(n.base()).unwrap_or(0.0))
                    .reduce(f64::min)
                    .unwrap_or(0.0)
            };
            (min(|base| base.x), min(|base| base.y))
        };
        for origin in &mut origins {
            if flow {
                origin.base_mut().x = None;
                origin.base_mut().y = None;
            } else {
                walkers::translate_subtree(origin, -x, -y);
            }
        }
        if origins.len() == 1 {
            let (member, clone) = clone_origin(
                &origins[0],
                &mut set.members[0],
                vec![1],
                "Alternate".into(),
                !flow,
                right_edge(&origins),
                &mut allocator,
                &mut taken,
            )?;
            set.members.push(member);
            origins.push(clone);
        }
        let marker = set.marker()?;
        let PenNode::Group(mut group) = make_group(
            group_id.as_str().to_owned(),
            &format!("{label} variants"),
            origins,
        ) else {
            unreachable!("make_group returns Group")
        };
        group.base.explain = Some(marker);
        group.container.layout = Some(if flow {
            LayoutMode::Horizontal
        } else {
            LayoutMode::None
        });
        if flow {
            group.container.gap = Some(jian_ops_schema::node::NumberOrExpression::Number(GAP));
        } else {
            group.base.x = Some(x);
            group.base.y = Some(y);
        }
        let before = self.snapshot_for_history();
        let siblings = siblings_mut(self.active_children_mut(), parent.as_ref())?;
        for (index, _) in selected.into_iter().rev() {
            siblings.remove(index);
        }
        siblings.insert(first_index, PenNode::Group(group));
        self.register_variant_origins(&set);
        self.set_single_selection(group_id.clone());
        self.history_push_past(before);
        Some(group_id)
    }

    /// Edit named axes as `Size: Small, Large | State: Default, Disabled`.
    /// Reassign existing origins without deleting any, then clone only
    /// missing combinations from the nearest existing variant.
    pub fn configure_component_variant_axes(&mut self, draft: &str) -> bool {
        let Some(axes) = parse_axes(draft) else {
            return false;
        };
        let id = self.selection.anchor.clone();
        let Some(group) = self.selected_node().filter(|_| self.is_editable(&id)) else {
            return false;
        };
        let Some(mut set) = ComponentVariantSet::from_group(group) else {
            return false;
        };
        if self.selection_count() != 1 || axes == set.axes {
            return false;
        }
        let choices = combinations(&axes);
        if choices.len() < set.members.len() {
            return false;
        }
        reassign_existing(&set.axes, &axes, &choices, &mut set.members);
        set.axes = axes;
        let children = group.children().map(Vec::as_slice).unwrap_or_default();
        let mut layout_x = right_edge(children);
        let free_layout = !group.is_auto_layout_container();
        let mut taken = self.collect_node_ids();
        let Ok(mut allocator) = SequentialIdAllocator::for_document(&self.doc, 1) else {
            return false;
        };
        let mut additions = Vec::new();
        let authored_count = set.members.len();
        for choice in choices {
            if set.for_choices(&choice).is_some() {
                continue;
            }
            let Some(source_index) = set.members[..authored_count]
                .iter()
                .enumerate()
                .min_by_key(|(_, member)| {
                    member
                        .choices
                        .iter()
                        .zip(&choice)
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .map(|(index, _)| index)
            else {
                return false;
            };
            let source = &mut set.members[source_index];
            let Some(origin) = direct_origin(children, &source.component_id) else {
                return false;
            };
            let label = set
                .axes
                .iter()
                .zip(&choice)
                .map(|(axis, index)| axis.values[*index].as_str())
                .collect::<Vec<_>>()
                .join(" / ");
            let Some((member, clone)) = clone_origin(
                origin,
                source,
                choice,
                label,
                free_layout,
                layout_x,
                &mut allocator,
                &mut taken,
            ) else {
                return false;
            };
            layout_x += extent(&clone) + GAP;
            additions.push(clone);
            set.members.push(member);
        }
        set.members.sort_by(|a, b| a.choices.cmp(&b.choices));
        let Some(marker) = set.marker() else {
            return false;
        };
        let before = self.snapshot_for_history();
        let Some(PenNode::Group(group)) = walkers::find_node_mut(self.active_children_mut(), &id)
        else {
            return false;
        };
        group.base.explain = Some(marker);
        group
            .children
            .get_or_insert_with(Vec::new)
            .extend(additions);
        self.register_variant_origins(&set);
        self.history_push_past(before);
        true
    }

    /// Insert a real Ref for the selected set's default or selected
    /// origin variant, next to (never nested inside) the set.
    pub fn insert_component_variant_instance(&mut self) -> Option<NodeId> {
        let selected = self.selected_node()?;
        if self.selection_count() != 1 {
            return None;
        }
        let (group, member_id) = if let Some(set) = ComponentVariantSet::from_group(selected) {
            let default = vec![0; set.axes.len()];
            let member = set.for_choices(&default).or_else(|| set.members.first())?;
            (selected, member.component_id.clone())
        } else {
            let (group, _) = set_for_component(&self.doc, selected.id_str())?;
            (group, selected.id_str().to_owned())
        };
        let group_id = NodeId::new_opt(group.id_str())?;
        let (parent, index) = walkers::find_parent_and_index(self.active_children(), &group_id)?;
        if parent.as_ref().is_some_and(|id| !self.is_editable(id)) {
            return None;
        }
        let flow = parent
            .as_ref()
            .and_then(|id| walkers::find_node(self.active_children(), id))
            .is_some_and(PenNodeExt::is_auto_layout_container);
        let bottom = group
            .children()
            .into_iter()
            .flatten()
            .map(|n| n.base().y.unwrap_or(0.0) + n.height_px().unwrap_or(80.0))
            .fold(0.0, f64::max);
        let base = PenNodeBase {
            name: Some(
                group
                    .base()
                    .name
                    .as_deref()
                    .unwrap_or("Component")
                    .to_owned(),
            ),
            x: (!flow).then(|| group.base().x.unwrap_or(0.0)),
            y: (!flow).then(|| group.base().y.unwrap_or(0.0) + bottom + GAP * 2.0),
            ..Default::default()
        };
        let mut allocator = SequentialIdAllocator::for_document(&self.doc, 1).ok()?;
        let id = allocator.allocate(&mut self.collect_node_ids()).ok()?;
        let instance = PenNode::Ref(RefNode {
            base: PenNodeBase {
                id: id.as_str().into(),
                ..base
            },
            target: member_id,
            descendants: None,
            children: None,
            state: None,
            bindings: None,
            events: None,
            lifecycle: None,
            semantics: None,
            gestures: None,
            route: None,
        });
        let before = self.snapshot_for_history();
        if !walkers::insert_into_parent(
            self.active_children_mut(),
            parent.as_ref(),
            Some(index + 1),
            instance,
        ) {
            return None;
        }
        self.set_single_selection(id.clone());
        self.history_push_past(before);
        Some(id)
    }

    pub fn set_instance_variant_axis(&mut self, axis: usize, value: usize) -> bool {
        let instance_id = self.selection.anchor.clone();
        if self.selection_count() != 1 || !self.is_editable(&instance_id) {
            return false;
        }
        let Some(PenNode::Ref(reference)) = self.selected_node() else {
            return false;
        };
        let Some((_, set)) = set_for_component(&self.doc, &reference.target) else {
            return false;
        };
        let Some(member) = set.axis_target(&reference.target, axis, value) else {
            return false;
        };
        self.set_instance_component(&instance_id, &NodeId::new(&member.component_id))
    }

    fn register_variant_origins(&mut self, set: &ComponentVariantSet) {
        for member in &set.members {
            let id = NodeId::new(&member.component_id);
            let name = walkers::find_node(self.active_children(), &id)
                .and_then(|node| node.base().name.clone())
                .unwrap_or_else(|| member.component_id.clone());
            self.components
                .register_document_component(&self.doc, id, name);
        }
    }
}

fn siblings<'a>(root: &'a [PenNode], parent: Option<&NodeId>) -> Option<&'a [PenNode]> {
    match parent {
        Some(id) => Some(walkers::find_node(root, id)?.children()?.as_slice()),
        None => Some(root),
    }
}

fn siblings_mut<'a>(
    root: &'a mut Vec<PenNode>,
    parent: Option<&NodeId>,
) -> Option<&'a mut Vec<PenNode>> {
    match parent {
        Some(id) => walkers::find_node_mut(root, id)?.children_mut(),
        None => Some(root),
    }
}

fn extent(node: &PenNode) -> f64 {
    node.width_px().unwrap_or(160.0).max(48.0)
}

fn right_edge(nodes: &[PenNode]) -> f64 {
    nodes
        .iter()
        .map(|node| node.base().x.unwrap_or(0.0) + extent(node))
        .fold(0.0, f64::max)
        + GAP
}

#[allow(clippy::too_many_arguments)]
fn clone_origin(
    original: &PenNode,
    source: &mut ComponentVariant,
    choices: Vec<usize>,
    label: String,
    free_layout: bool,
    x: f64,
    allocator: &mut dyn IdAllocator,
    taken: &mut HashSet<NodeId>,
) -> Option<(ComponentVariant, PenNode)> {
    let mut copy = walkers::deep_clone_with_allocator(original, allocator, taken).ok()?;
    let base = copy.base_mut();
    base.name = Some(label);
    base.x = free_layout.then_some(x);
    base.y = free_layout.then_some(0.0);
    let member = ComponentVariant {
        component_id: copy.id_str().into(),
        choices,
        links: links::cloned_links(original, &copy, source),
    };
    Some((member, copy))
}

/// Preserve known axis/value associations first. When reshaping or
/// relabeling the matrix, fill remaining cells in previous matrix order.
fn reassign_existing(
    old: &[VariantAxis],
    new: &[VariantAxis],
    choices: &[Vec<usize>],
    members: &mut [ComponentVariant],
) {
    members.sort_by(|a, b| a.choices.cmp(&b.choices));
    let old_indices: Vec<_> = new
        .iter()
        .map(|axis| {
            old.iter()
                .position(|prior| prior.name.eq_ignore_ascii_case(&axis.name))
        })
        .collect();
    let mut reserved = BTreeSet::new();
    let mut pending = Vec::new();
    for (index, member) in members.iter_mut().enumerate() {
        let found = new
            .iter()
            .zip(&old_indices)
            .map(|(axis, old_index)| {
                let Some(i) = *old_index else { return Some(0) };
                let old_value = &old[i].values[member.choices[i]];
                axis.values
                    .iter()
                    .position(|value| value.eq_ignore_ascii_case(old_value))
            })
            .collect::<Option<Vec<_>>>();
        if let Some(found) = found.filter(|choice| reserved.insert(choice.clone())) {
            member.choices = found;
        } else {
            pending.push(index);
        }
    }
    let vacant = choices.iter().filter(|choice| !reserved.contains(*choice));
    for (index, choice) in pending.into_iter().zip(vacant) {
        members[index].choices = choice.clone();
    }
}
