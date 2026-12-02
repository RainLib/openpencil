//! Editable free-layout Frame wrapping for the professional Layers menu.

use crate::command_node::build_empty_frame;
use crate::{DocRect, EditorState, IdAllocError, IdAllocator, NodeId, PenNodeExt};
use jian_ops_schema::{
    node::{ContainerProps, CornerRadius, LayoutMode, PenNode, PenNodeBase},
    sizing::{SizeLimits, SizingBehavior},
    style::PenFill,
};
use op_util::hex_color::{parse_hex_rgba8, HexOptions};
use std::collections::HashSet;
use std::ops::Range;

struct FramePlan {
    parent_slot: Option<usize>,
    slots: Range<usize>,
    bounds: DocRect,
}

fn plain_basis(base: &PenNodeBase, props: &ContainerProps) -> bool {
    base.locked != Some(true)
        && base.visible != Some(false)
        && base.rotation.unwrap_or(0.0).rem_euclid(360.0) == 0.0
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
        && base.pin != Some(true)
        && base.enabled.is_none()
        && base.constraints.is_none()
        && base.mask_type.is_none()
        && base.blend_mode.is_none()
        && base.theme.is_none()
        && base.transition.is_none()
        && base.animations.as_ref().is_none_or(Vec::is_empty)
        && base
            .opacity
            .as_ref()
            .is_none_or(|o| o.as_number() == Some(1.0))
        && matches!(props.layout, None | Some(LayoutMode::None))
        && props.limits == SizeLimits::default()
        && props.padding.is_none()
        && props.sticky_children.is_none()
        && props.audio_tracks.is_none()
        && props.effects.as_ref().is_none_or(Vec::is_empty)
}

fn fixed_bounds(node: &PenNode) -> Option<DocRect> {
    let base = node.base();
    let r = DocRect {
        x: base.x.unwrap_or(0.0),
        y: base.y.unwrap_or(0.0),
        w: node.width_px()?,
        h: node.height_px()?,
    };
    let right = r.x + r.w;
    let bottom = r.y + r.h;
    ([r.x, r.y, r.w, r.h, right, bottom]
        .into_iter()
        .all(f64::is_finite)
        && right > r.x
        && bottom > r.y)
        .then_some(r)
}

fn rectangle_bounds(node: &PenNode) -> Option<DocRect> {
    let PenNode::Rectangle(r) = node else {
        return None;
    };
    if !plain_basis(&r.base, &r.container)
        || r.children
            .as_ref()
            .is_some_and(|children| !children.is_empty())
        || r.state.is_some()
        || r.bindings.is_some()
        || r.events.is_some()
        || r.lifecycle.is_some()
        || r.semantics.is_some()
        || r.gestures.is_some()
        || r.route.is_some()
        || r.container.stroke.is_some()
        || !matches!(
            r.container.corner_radius,
            None | Some(CornerRadius::Uniform(0.0))
        )
    {
        return None;
    }
    let [PenFill::Solid(paint)] = r.container.fill.as_deref()? else {
        return None;
    };
    if paint.opacity.is_some_and(|o| o != 1.0)
        || paint.blend_mode.is_some()
        || parse_hex_rgba8(&paint.color, HexOptions::LENIENT)?[3] != 255
    {
        return None;
    }
    fixed_bounds(node)
}

fn plain_parent(node: &PenNode) -> Option<DocRect> {
    let PenNode::Frame(frame) = node else {
        return None;
    };
    if !plain_basis(&frame.base, &frame.container)
        || frame.container.layout != Some(LayoutMode::None)
        || !matches!(
            frame.container.corner_radius,
            None | Some(CornerRadius::Uniform(0.0))
        )
        || frame.reusable == Some(true)
        || frame.slot.is_some()
        || frame.bindings.is_some()
        || frame.state.is_some()
        || frame.events.is_some()
        || frame.lifecycle.is_some()
        || frame.semantics.is_some()
        || frame.gestures.is_some()
        || frame.route.is_some()
        || frame.screen.is_some()
        || frame.breakpoint.is_some()
    {
        return None;
    }
    fixed_bounds(node)
}

fn plan(state: &EditorState, target: &NodeId) -> Option<FramePlan> {
    if !state.is_selected(target) {
        return None;
    }
    let selected = &state.selection.set;
    if selected.iter().any(|id| {
        state.ui.variables.fill_refs.contains_key(id)
            || state.ui.variables.stroke_refs.contains_key(id)
    }) {
        return None;
    }
    let ids: HashSet<_> = selected.iter().map(NodeId::as_str).collect();
    let take = |siblings: &[PenNode], parent_slot, parent: Option<DocRect>| {
        let first = siblings
            .iter()
            .position(|node| ids.contains(node.id_str()))?;
        let slots = first..first.checked_add(ids.len())?;
        let group = siblings.get(slots.clone())?;
        if !group.iter().any(|node| node.id_str() == target.as_str())
            || !group.iter().all(|node| ids.contains(node.id_str()))
        {
            return None;
        }
        let bounds = group
            .iter()
            .map(rectangle_bounds)
            .collect::<Option<Vec<_>>>()?;
        let bounds = crate::geometry::union_of(bounds.into_iter());
        if ![bounds.w, bounds.h].into_iter().all(f64::is_finite) {
            return None;
        }
        // The layout engine rounds a child's offset independently of its
        // parent's position. Keep fractional authored origins, but don't
        // offer a wrap which would visibly move a leaf as it is reparented.
        if !group.iter().all(|node| {
            let base = node.base();
            (base.x.unwrap_or(0.0) - bounds.x).fract() == 0.0
                && (base.y.unwrap_or(0.0) - bounds.y).fract() == 0.0
                && (parent.is_none() || base.x.is_some() || base.y.is_some())
        }) {
            return None;
        }
        // Keep clipped/outside and responsive-layout cases out of this
        // measured slice. Parent coordinates themselves never change.
        if parent.is_some_and(|p| {
            bounds.x < 0.0
                || bounds.y < 0.0
                || bounds.x + bounds.w > p.w
                || bounds.y + bounds.h > p.h
        }) {
            return None;
        }
        Some(FramePlan {
            parent_slot,
            slots,
            bounds,
        })
    };
    let roots = state.active_children();
    if roots.iter().any(|node| node.id_str() == target.as_str()) {
        return take(roots, None, None);
    }
    roots.iter().enumerate().find_map(|(i, node)| {
        let siblings = node.children()?;
        if !siblings
            .iter()
            .any(|child| child.id_str() == target.as_str())
        {
            return None;
        }
        if state.is_node_collapsed(&NodeId::new(node.id_str())) {
            return None;
        }
        take(siblings, Some(i), Some(plain_parent(node)?))
    })
}

#[cfg(test)]
#[path = "layer_frame_selection_tests.rs"]
mod tests;

pub(super) fn frame_name(roots: &[PenNode]) -> String {
    fn collect<'a>(nodes: &'a [PenNode], names: &mut HashSet<&'a str>) {
        for node in nodes {
            if let Some(name) = node.base().name.as_deref() {
                names.insert(name);
            }
            if let Some(children) = node.children() {
                collect(children, names);
            }
        }
    }
    let mut used = HashSet::new();
    collect(roots, &mut used);
    (1..)
        .map(|n| format!("Frame {n}"))
        .find(|name| !used.contains(name.as_str()))
        .unwrap()
}

fn wrap_node(id: &NodeId, name: String, r: DocRect, children: Vec<PenNode>) -> PenNode {
    let mut frame = build_empty_frame(
        PenNodeBase {
            id: id.as_str().into(),
            name: Some(name),
            x: Some(r.x),
            y: Some(r.y),
            ..Default::default()
        },
        ContainerProps {
            width: Some(SizingBehavior::Number(r.w)),
            height: Some(SizingBehavior::Number(r.h)),
            layout: Some(LayoutMode::None),
            ..Default::default()
        },
    );
    frame.children = Some(children);
    PenNode::Frame(frame)
}

impl EditorState {
    pub fn can_frame_layer_selection(&self, target: &NodeId) -> bool {
        plan(self, target).is_some()
    }

    /// Wrap one contiguous sibling cohort, preserving its paint order,
    /// world positions and IDs. Activate against the current document.
    pub fn frame_layer_selection(
        &mut self,
        target: &NodeId,
        allocator: &mut dyn IdAllocator,
    ) -> Result<Option<NodeId>, IdAllocError> {
        let Some(FramePlan {
            parent_slot,
            slots,
            bounds,
        }) = plan(self, target)
        else {
            return Ok(None);
        };
        let id = allocator.allocate(&mut self.collect_node_ids())?;
        let name = frame_name(self.active_children());
        let before = self.snapshot_for_history();
        let roots = self.active_children_mut();
        let siblings = match parent_slot {
            None => roots,
            Some(i) => match &mut roots[i] {
                PenNode::Frame(frame) => frame.children.as_mut().expect("validated child cohort"),
                _ => unreachable!("validated parent frame"),
            },
        };
        let index = slots.start;
        let children = siblings
            .drain(slots)
            .map(|mut node| {
                let b = node.base_mut();
                b.x = Some(b.x.unwrap_or(0.0) - bounds.x);
                b.y = Some(b.y.unwrap_or(0.0) - bounds.y);
                node
            })
            .collect();
        siblings.insert(index, wrap_node(&id, name, bounds, children));
        self.editor_ui.collapsed_layers.insert(id.clone());
        self.set_single_selection(id.clone());
        self.history_push_past(before);
        Ok(Some(id))
    }
}
