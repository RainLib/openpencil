use super::*;
use crate::id_allocator::{IdAllocator, SequentialIdAllocator};
use crate::pen_node_ext::make_group;
use crate::EditorState;
use jian_ops_schema::node::{CornerRadius, LayoutMode, NumberOrExpression, Padding, PenNodeBase};
use jian_ops_schema::sizing::{SizingBehavior, SizingKeyword};
use jian_ops_schema::style::{PenFill, PenStroke, SolidFillBody, StrokeAlign, StrokeThickness};

const GAP: f64 = 24.0;
const VARIANT_SPACING: f64 = 20.0;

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
        let single = origins.len() == 1;
        let names = if single {
            let first = label.trim();
            let second = format!("{first}-2");
            if is_label(first) && is_label(&second) {
                vec![first.to_owned(), second]
            } else {
                vec!["Default".into(), "Alternate".into()]
            }
        } else {
            (0..origins.len())
                .map(|n| match n {
                    0 => "Default".into(),
                    1 => "Alternate".into(),
                    _ => format!("Variant {}", n + 1),
                })
                .collect()
        };
        let name = if single {
            "Variants".into()
        } else {
            format!("{label} variants")
        };
        let mut set = ComponentVariantSet {
            version: VERSION,
            native_order: false,
            axes: vec![VariantAxis {
                name: if single { "variant" } else { "Variant" }.into(),
                values: names,
            }],
            members: origins
                .iter()
                .enumerate()
                .map(|(i, member)| ComponentVariant {
                    component_id: member.id_str().into(),
                    choices: vec![i],
                    links: links::authored_links(&origins[0], member),
                    native_template: None,
                })
                .collect(),
        };
        let parent_flow = parent
            .as_ref()
            .and_then(|id| walkers::find_node(children, id))
            .is_some_and(PenNodeExt::is_auto_layout_container);
        let (x, y) = if parent_flow {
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
        let wrapper_flow = single || parent_flow;
        for origin in &mut origins {
            if wrapper_flow {
                origin.base_mut().x = None;
                origin.base_mut().y = None;
            } else {
                walkers::translate_subtree(origin, -x, -y);
            }
        }
        let mut focus = group_id.clone();
        if single {
            let (member, clone) = clone_origin(
                &origins[0],
                &mut set.members[0],
                vec![1],
                label.clone(),
                false,
                0.0,
                &mut allocator,
                &mut taken,
                false,
            )?;
            focus = NodeId::new(&member.component_id);
            set.members.push(member);
            origins.push(clone);
        }
        let marker = set.marker()?;
        let PenNode::Group(mut group) = make_group(group_id.as_str().to_owned(), &name, origins)
        else {
            unreachable!("make_group returns Group")
        };
        group.base.explain = Some(marker);
        group.container.layout = Some(if wrapper_flow {
            LayoutMode::Horizontal
        } else {
            LayoutMode::None
        });
        if wrapper_flow {
            group.container.gap = Some(NumberOrExpression::Number(if single {
                VARIANT_SPACING
            } else {
                GAP
            }));
        }
        if !parent_flow {
            let inset = if single { VARIANT_SPACING } else { 0.0 };
            group.base.x = Some(x - inset);
            group.base.y = Some(y - inset);
        }
        group.container.corner_radius = Some(CornerRadius::Uniform(5.0));
        group.container.stroke = Some(PenStroke {
            thickness: StrokeThickness::Uniform(1.0),
            align: Some(StrokeAlign::Center),
            join: None,
            cap: None,
            dash_pattern: Some(vec![4.0, 2.0]),
            dash_offset: None,
            dash_placement: None,
            fill: Some(vec![PenFill::Solid(SolidFillBody {
                color: "#D480FF".into(),
                explain: None,
                opacity: None,
                blend_mode: None,
            })]),
        });
        if single {
            group.container.padding = Some(Padding::Uniform(VARIANT_SPACING));
            group.container.width = Some(SizingBehavior::Keyword(SizingKeyword::FitContent));
            group.container.height = group.container.width.clone();
        }
        let before = self.snapshot_for_history();
        let siblings = siblings_mut(self.active_children_mut(), parent.as_ref())?;
        for (index, _) in selected.into_iter().rev() {
            siblings.remove(index);
        }
        siblings.insert(first_index, PenNode::Group(group));
        self.register_variant_origins(&set);
        self.set_single_selection(focus);
        self.history_push_past(before);
        Some(group_id)
    }

    fn canvas_variant_context(&self) -> Option<(&PenNode, ComponentVariantSet, Option<&str>)> {
        if self.selection_count() != 1 {
            return None;
        }
        let selected = self.selected_node()?;
        if let Some(set) = ComponentVariantSet::from_group(selected) {
            return Some((selected, set, None));
        }
        let children = self.active_children();
        let (parent, _) = walkers::find_parent_and_index(children, &self.selection.anchor)?;
        let group = walkers::find_node(children, &parent?)?;
        let set = ComponentVariantSet::from_group(group)?;
        set.member(selected.id_str())?;
        Some((group, set, Some(selected.id_str())))
    }

    /// `None` for an ordinary selection, otherwise whether the selected
    /// variant or set has a working Add Variant control.
    pub fn canvas_variant_selection(&self) -> Option<bool> {
        let (group, set, member) = self.canvas_variant_context()?;
        Some(self.variant_add_axis(group, &set, member).is_some())
    }

    fn variant_add_axis(
        &self,
        group: &PenNode,
        set: &ComponentVariantSet,
        selected_member: Option<&str>,
    ) -> Option<usize> {
        if set.members.len() >= MAX_VARIANTS
            || !self.is_editable(&NodeId::new_opt(group.id_str())?)
            || selected_member.is_some_and(|id| !self.is_editable(&NodeId::new(id)))
        {
            return None;
        }
        let mut axes = set
            .axes
            .iter()
            .enumerate()
            .filter(|(_, axis)| axis.values.len() < MAX_AXIS_VALUES)
            .map(|(index, _)| index);
        if !set.native_order {
            return axes.next();
        }
        // Mounted external libraries use the separate paint projection.
        // Its native writer does not yet admit new variant sources.
        if !self
            .editor_ui
            .left_assets
            .linked_libraries(self.document_generation())
            .is_empty()
        {
            return None;
        }
        let source = selected_member
            .and_then(|id| set.member(id))
            .or_else(|| set.default_member())?;
        // A wildcard on the candidate axis can hide a new value. Prefer an
        // axis whose extension is visible under first-match semantics, while
        // keeping the original order and every existing selector unchanged.
        axes.min_by_key(|&axis| {
            set.members.iter().any(|earlier| {
                earlier.choices[axis] == ANY_VARIANT_VALUE
                    && earlier.choices.iter().zip(&source.choices).enumerate().all(
                        |(i, (&rule, &choice))| {
                            i == axis || rule == ANY_VARIANT_VALUE || rule == concrete(choice)
                        },
                    )
            })
        })
    }

    /// Add an editable source from the selected member (or the set's
    /// default). The existing sources and their live references stay put.
    pub fn append_component_variant(&mut self) -> Option<NodeId> {
        let (group, mut set, member) = self.canvas_variant_context()?;
        let axis = self.variant_add_axis(group, &set, member)?;
        let source_id = member.or_else(|| set.default_member().map(|m| m.component_id.as_str()))?;
        let index = set
            .members
            .iter()
            .position(|m| m.component_id == source_id)?;
        let children = group.children()?;
        let source = variant_origin(children, source_id, set.native_order)?;
        let name = source.base().name.as_deref().unwrap_or("Variant");
        let mut choices = set.members[index].choices.clone();
        let values = &mut set.axes[axis].values;
        let stem = values
            .get(choices[axis])
            .map(String::as_str)
            .unwrap_or(name.trim());
        let value = (2..=MAX_AXIS_VALUES + 1).find_map(|serial| {
            let candidate = format!("{stem}-{serial}");
            let candidate = if is_label(&candidate) {
                candidate
            } else {
                format!("Variant {serial}")
            };
            let lower = candidate.to_lowercase();
            (!values.iter().any(|value| value.to_lowercase() == lower)).then_some(candidate)
        })?;
        choices[axis] = values.len();
        values.push(value);
        let mut allocator = SequentialIdAllocator::for_document(&self.doc, 1).ok()?;
        let native = set.native_order;
        let flow = group.is_auto_layout_container();
        let (addition, copy) = clone_origin(
            source,
            &mut set.members[index],
            choices,
            name.to_owned(),
            !flow,
            right_edge(children) - GAP + VARIANT_SPACING,
            &mut allocator,
            &mut self.collect_node_ids(),
            native,
        )?;
        let selected = NodeId::new_opt(&addition.component_id)?;
        let group_id = NodeId::new_opt(group.id_str())?;
        set.members.push(addition);
        let marker = set.marker()?;
        let before = self.snapshot_for_history();
        let PenNode::Group(group) = walkers::find_node_mut(self.active_children_mut(), &group_id)?
        else {
            return None;
        };
        group.base.explain = Some(marker);
        let children = group.children.as_mut()?;
        // Freeform Pen lists are authored back-to-front. The new rule is
        // last on disk but its layer is first in canonical paint order.
        if native && !flow {
            children.insert(0, copy);
        } else {
            children.push(copy);
        }
        self.register_variant_origins(&set);
        self.set_single_selection(selected.clone());
        self.history_push_past(before);
        Some(selected)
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
                false,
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
            let member = set.default_member()?;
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
    native: bool,
) -> Option<(ComponentVariant, PenNode)> {
    let mut copy = if native {
        walkers::deep_clone_preserving_children(original, allocator, taken)
    } else {
        walkers::deep_clone_with_allocator(original, allocator, taken)
    }
    .ok()?;
    let base = copy.base_mut();
    base.name = Some(label);
    base.x = free_layout.then_some(x);
    base.y = free_layout.then_some(0.0);
    let member = ComponentVariant {
        component_id: copy.id_str().into(),
        choices,
        links: if native {
            BTreeMap::new()
        } else {
            links::cloned_links(original, &copy, source)
        },
        native_template: native.then(|| {
            source
                .native_template
                .clone()
                .unwrap_or_else(|| original.id_str().into())
        }),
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
