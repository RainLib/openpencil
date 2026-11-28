//! A Scale gesture is one uniform transform, not a series of Move resize edits.
//! The same validated replacement can be used in an isolated paint draft or
//! applied as one history transaction. Nothing in a rejected subtree is edited.

use crate::geometry::union_of;
use crate::pen_node_ext::PenNodeExt;
use crate::walkers::{find_node, find_node_mut, find_parent_and_index};
use crate::{own_bounds, DocRect, EditorState, NodeId};
use jian_ops_schema::node::container::{ContainerProps, CornerRadius, LayoutMode};
use jian_ops_schema::node::text::{TextContent, TextGrowth};
use jian_ops_schema::node::PenNode;
use jian_ops_schema::sizing::{SizeLimits, SizingBehavior};
use jian_ops_schema::style::{PenEffect, PenFill, PenStroke, StrokeThickness};

mod inspector;
pub use inspector::{ScaleButton, ScaleField, ScaleInspector, ScalePivot, SCALE_PRESETS};

/// A point in the selected rectangle, expressed in fractions of its size.
/// Pointer handles use the opposing corner or side midpoint, and a discrete
/// action can use the same seam for a 3×3 anchor (including the center).
#[derive(Debug, Clone, Copy)]
pub struct ScaleAnchor {
    pub x: f64,
    pub y: f64,
}

/// The source of truth at press time. An edit, page switch, replacement or
/// different selection invalidates the gesture rather than replaying over it.
#[derive(Debug, Clone)]
pub struct ScaleSelection {
    selection: Vec<NodeId>,
    targets: Vec<(NodeId, DocRect)>,
    generation: u64,
    revision: u64,
    page: usize,
    bounds: DocRect,
    radians: f64,
}

#[derive(Debug)]
pub struct ScaleEdit {
    source: ScaleSelection,
    replacements: Vec<(NodeId, PenNode)>,
}

impl ScaleSelection {
    /// `layout` resolves visible roots and intrinsic text dimensions. Fixed
    /// boxes and positions keep their authored precision in the free plane.
    pub fn capture(
        state: &EditorState,
        mut layout: impl FnMut(&NodeId) -> Option<DocRect>,
    ) -> Option<Self> {
        let mut targets = Vec::new();
        let mut world = Vec::new();
        let mut radians = 0.0;
        for root in scale_roots(state)? {
            let mut rect = layout(root.id)?;
            (rect.x, rect.y) = root.position;
            // The renderer can snap resolved layout to pixels. Use the
            // literal size of fixed geometry so a saved fractional drag
            // does not jump in the inspector or rebase the next edit.
            if matches!(root.node, PenNode::Rectangle(_) | PenNode::Frame(_)) {
                let authored = own_bounds(root.node);
                (rect.w, rect.h) = (authored.w, authored.h);
            }
            if !valid_bounds(rect) {
                return None;
            }
            radians = root.node.base().rotation.unwrap_or(0.0).to_radians();
            targets.push((root.id.clone(), rect));
            world.push(rotated_bounds(rect, radians));
        }
        let bounds = union_of(world.into_iter());
        if !valid_bounds(bounds) {
            return None;
        }
        Some(Self {
            selection: state.selection.set.clone(),
            targets,
            generation: state.document_generation(),
            revision: state.document_revision(),
            page: state.ui.active_page_index,
            bounds,
            radians,
        })
    }

    pub fn bounds(&self) -> DocRect {
        self.bounds
    }

    /// The inspector displays the AABB, while a single rotated object's
    /// pointer grips follow its local axes. Multi-selection uses the union.
    pub fn handle_geometry(&self) -> (DocRect, f64) {
        match self.targets.as_slice() {
            [(_, rect)] if self.selection.len() == 1 => (*rect, self.radians),
            _ => (self.bounds, 0.0),
        }
    }

    pub fn current(&self, state: &EditorState) -> bool {
        state.document_revision() == self.revision
            && self.same_target(state)
            && scale_write_allowed(state)
    }

    fn same_target(&self, state: &EditorState) -> bool {
        state.document_generation() == self.generation
            && state.ui.active_page_index == self.page
            && state.selection_count() == self.selection.len()
            && self.selection.iter().all(|id| state.is_selected(id))
    }

    /// Build a detached edit. A unit factor returns no edit and leaves both
    /// history stacks alone. The anchor's absolute position stays fixed.
    pub fn prepare(
        &self,
        state: &EditorState,
        factor: f64,
        anchor: ScaleAnchor,
    ) -> Option<ScaleEdit> {
        self.prepare_with_axes(state, factor, anchor, self.bounds, 0.0)
    }

    pub fn prepare_from_handle(
        &self,
        state: &EditorState,
        factor: f64,
        anchor: ScaleAnchor,
    ) -> Option<ScaleEdit> {
        let (rect, radians) = self.handle_geometry();
        self.prepare_with_axes(state, factor, anchor, rect, radians)
    }

    fn prepare_with_axes(
        &self,
        state: &EditorState,
        factor: f64,
        anchor: ScaleAnchor,
        axes: DocRect,
        radians: f64,
    ) -> Option<ScaleEdit> {
        if !self.current(state)
            || !factor.is_finite()
            || factor <= 0.0
            || factor == 1.0
            || !(0.0..=1.0).contains(&anchor.x)
            || !(0.0..=1.0).contains(&anchor.y)
        {
            return None;
        }
        let dx = axes.w * (anchor.x - 0.5);
        let dy = axes.h * (anchor.y - 0.5);
        let (sin, cos) = radians.sin_cos();
        let px = axes.x + axes.w * 0.5 + dx * cos - dy * sin;
        let py = axes.y + axes.h * 0.5 + dx * sin + dy * cos;
        let scale = |v: f64, p: f64| (v - p) * (factor - 1.0);
        let scaled_bounds = DocRect {
            x: self.bounds.x + scale(self.bounds.x, px),
            y: self.bounds.y + scale(self.bounds.y, py),
            w: self.bounds.w * factor,
            h: self.bounds.h * factor,
        };
        if !valid_bounds(scaled_bounds) {
            return None;
        }
        let mut replacements = Vec::with_capacity(self.targets.len());
        for (id, rect) in &self.targets {
            let delta = (scale(rect.x, px), scale(rect.y, py));
            let mut node = find_node(state.active_children(), id)?.clone();
            scale_node(&mut node, factor, Some(delta))?;
            replacements.push((id.clone(), node));
        }
        Some(ScaleEdit {
            source: self.clone(),
            replacements,
        })
    }
}

impl ScaleEdit {
    /// Paint uses only the active page's detached roots. The live document,
    /// collaboration publisher, persistence and history do not see a draft.
    pub fn preview_roots(&self, state: &EditorState) -> Option<Vec<PenNode>> {
        if !self.source.current(state) {
            return None;
        }
        let mut roots = state.active_children().to_vec();
        for (id, node) in &self.replacements {
            *find_node_mut(&mut roots, id)? = node.clone();
        }
        Some(roots)
    }

    pub fn commit(self, state: &mut EditorState) -> bool {
        if !self.source.current(state) || scale_roots(state).is_none() {
            return false;
        }
        let mut changed = false;
        for (id, replacement) in &self.replacements {
            let Some(node) = find_node(state.active_children(), id) else {
                return false;
            };
            changed |= node != replacement;
        }
        if !changed {
            return false;
        }
        let before = state.snapshot_for_history();
        for (id, replacement) in self.replacements {
            // Root normalization removes any descendant of a replacement.
            *find_node_mut(state.active_children_mut(), &id).expect("validated Scale root") =
                replacement;
        }
        state.history_push_past(before);
        true
    }
}

fn valid_bounds(r: DocRect) -> bool {
    (r.w as f32) > 0.0
        && (r.h as f32) > 0.0
        && [r.x, r.y, r.w, r.h, r.x + r.w, r.y + r.h]
            .into_iter()
            .all(fits_scene)
}

fn rotated_bounds(r: DocRect, radians: f64) -> DocRect {
    let (sin, cos) = radians.sin_cos();
    let w = r.w * cos.abs() + r.h * sin.abs();
    let h = r.w * sin.abs() + r.h * cos.abs();
    DocRect {
        x: r.x + (r.w - w) * 0.5,
        y: r.y + (r.h - h) * 0.5,
        w,
        h,
    }
}

fn scale_write_allowed(state: &EditorState) -> bool {
    use crate::collab_gate::{
        CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUnsupportedFeature,
    };
    state
        .editor_ui
        .collab
        .gate(
            CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                CollabUnsupportedFeature::BulkWrite,
            )),
            CollabEditSource::User,
        )
        .is_ok()
}

/// No partial fallback to Move. A selected ancestor owns its descendants;
/// otherwise a selected node needs a fixed, untransformed parental plane.
struct ScaleRoot<'a> {
    id: &'a NodeId,
    node: &'a PenNode,
    position: (f64, f64),
}

fn scale_roots(state: &EditorState) -> Option<Vec<ScaleRoot<'_>>> {
    if state.selection.is_empty() || !scale_write_allowed(state) {
        return None;
    }
    let roots = state.active_children();
    let mut out = Vec::new();
    'targets: for target in &state.selection.set {
        let node = find_node(roots, target)?;
        if !target.is_real()
            || node.base().visible == Some(false)
            || node.base().locked == Some(true)
        {
            return None;
        }
        let mut cursor = target.clone();
        let mut x = node.base().x.unwrap_or_default();
        let mut y = node.base().y.unwrap_or_default();
        let mut supported_plane = true;
        while let Some((Some(id), _)) = find_parent_and_index(roots, &cursor) {
            if state.is_selected(&id) {
                continue 'targets;
            }
            let parent = find_node(roots, &id)?;
            supported_plane &= supports_parent_plane(parent);
            x += parent.base().x.unwrap_or_default();
            y += parent.base().y.unwrap_or_default();
            cursor = id;
        }
        if !supported_plane || !supports_node(node, true) {
            return None;
        }
        out.push(ScaleRoot {
            id: target,
            node,
            position: (x, y),
        });
    }
    Some(out)
}

fn supports_parent_plane(node: &PenNode) -> bool {
    // Parent bounds and origin must not depend on this child's size.
    base_supported(node, false)
        && node.base().visible != Some(false)
        && match node {
            PenNode::Frame(n) if n.reusable != Some(true) && n.bindings.is_none() => {
                free_fixed(&n.container)
            }
            PenNode::Rectangle(n) if n.bindings.is_none() => free_fixed(&n.container),
            _ => false,
        }
}

fn base_supported(node: &PenNode, allow_rotation: bool) -> bool {
    let b = node.base();
    b.locked != Some(true)
        && b.flip_x != Some(true)
        && b.flip_y != Some(true)
        && b.rotation
            .is_none_or(|r| r == 0.0 || (allow_rotation && fits_scene(r)))
        && b.constraints.is_none()
        && b.pin != Some(true)
        && b.mask_type.is_none()
        && b.animations.as_ref().is_none_or(Vec::is_empty)
        && b.transition.is_none()
        && b.x.is_none_or(fits_scene)
        && b.y.is_none_or(fits_scene)
}

fn supports_node(node: &PenNode, selected_root: bool) -> bool {
    base_supported(node, selected_root && matches!(node, PenNode::Rectangle(_)))
        && match node {
            PenNode::Frame(n) if n.reusable != Some(true) && n.bindings.is_none() => {
                supports_container(&n.container)
            }
            PenNode::Rectangle(n) if n.bindings.is_none() => supports_container(&n.container),
            PenNode::Text(n) => {
                matches!(n.content, TextContent::Plain(_))
                    && n.font_size_px().is_some_and(|v| fits_scene(v) && v > 0.0)
                    && n.letter_spacing.is_none_or(fits_scene)
                    && numeric_or_auto(&n.width)
                    && numeric_or_auto(&n.height)
                    && (!matches!(
                        n.text_growth,
                        Some(TextGrowth::FixedWidth | TextGrowth::FixedWidthHeight)
                    ) || n.width.as_ref().is_some_and(positive_numeric))
                    && (!matches!(n.text_growth, Some(TextGrowth::FixedWidthHeight))
                        || n.height.as_ref().is_some_and(positive_numeric))
                    && n.limits == SizeLimits::default()
                    && n.bindings.is_none()
                    && supports_paint(&n.fill, &n.effects)
            }
            _ => false,
        }
        && node
            .children()
            .is_none_or(|children| children.iter().all(|node| supports_node(node, false)))
}

fn free_fixed(c: &ContainerProps) -> bool {
    matches!(c.layout, None | Some(LayoutMode::None))
        && c.width.as_ref().is_some_and(positive_numeric)
        && c.height.as_ref().is_some_and(positive_numeric)
        && c.limits == SizeLimits::default()
        && c.padding.is_none()
        && c.gap.is_none()
}

fn supports_container(c: &ContainerProps) -> bool {
    free_fixed(c)
        && c.sticky_children.as_ref().is_none_or(Vec::is_empty)
        && !matches!(c.corner_radius, Some(CornerRadius::Expression(_)))
        && c.stroke.as_ref().is_none_or(|s| solid(&s.fill))
        && supports_paint(&c.fill, &c.effects)
}

fn solid(fill: &Option<Vec<PenFill>>) -> bool {
    fill.as_ref()
        .is_none_or(|layers| layers.iter().all(|fill| matches!(fill, PenFill::Solid(_))))
}

fn supports_paint(fill: &Option<Vec<PenFill>>, effects: &Option<Vec<PenEffect>>) -> bool {
    solid(fill) && effects.as_ref().is_none_or(Vec::is_empty)
}

fn positive_numeric(size: &SizingBehavior) -> bool {
    matches!(size, SizingBehavior::Number(n) if fits_scene(*n) && *n > 0.0)
}

fn numeric_or_auto(size: &Option<SizingBehavior>) -> bool {
    size.as_ref()
        .is_none_or(|size| matches!(size, SizingBehavior::Number(n) if fits_scene(*n) && *n >= 0.0))
}

fn fits_scene(v: f64) -> bool {
    (v as f32).is_finite()
}

fn checked(v: f64) -> Option<f64> {
    fits_scene(v).then_some(v)
}

fn scale_node(node: &mut PenNode, factor: f64, root_delta: Option<(f64, f64)>) -> Option<()> {
    let base = node.base_mut();
    if let Some((dx, dy)) = root_delta {
        if dx != 0.0 {
            base.x = Some(checked(base.x.unwrap_or_default() + dx)?);
        }
        if dy != 0.0 {
            base.y = Some(checked(base.y.unwrap_or_default() + dy)?);
        }
    } else {
        scale_optional(&mut base.x, factor)?;
        scale_optional(&mut base.y, factor)?;
    }
    match node {
        PenNode::Frame(n) => scale_container(&mut n.container, factor)?,
        PenNode::Rectangle(n) => scale_container(&mut n.container, factor)?,
        PenNode::Text(n) => {
            scale_dimension(&mut n.width, factor)?;
            scale_dimension(&mut n.height, factor)?;
            let size = checked(n.font_size_px()? * factor)?;
            if (size as f32) <= 0.0 {
                return None;
            }
            n.font_size = Some(size.into());
            scale_optional(&mut n.letter_spacing, factor)?;
            // The canonical line-height is already unitless.
        }
        _ => return None,
    }
    if let Some(children) = node.children_mut() {
        for child in children {
            scale_node(child, factor, None)?;
        }
    }
    Some(())
}

fn scale_optional(value: &mut Option<f64>, factor: f64) -> Option<()> {
    if let Some(value) = value {
        *value = checked(*value * factor)?;
    }
    Some(())
}

fn scale_dimension(dimension: &mut Option<SizingBehavior>, factor: f64) -> Option<()> {
    match dimension {
        Some(SizingBehavior::Number(v)) => {
            let scaled = checked(*v * factor)?;
            if *v > 0.0 && (scaled as f32) <= 0.0 {
                return None;
            }
            *v = scaled;
        }
        None => (),
        _ => return None,
    }
    Some(())
}

fn scale_container(container: &mut ContainerProps, factor: f64) -> Option<()> {
    scale_dimension(&mut container.width, factor)?;
    scale_dimension(&mut container.height, factor)?;
    match container.corner_radius.as_mut() {
        Some(CornerRadius::Uniform(r)) => *r = checked(*r * factor)?,
        Some(CornerRadius::PerCorner(radii)) => {
            for r in radii {
                *r = checked(*r * factor)?;
            }
        }
        Some(CornerRadius::Expression(_)) => return None,
        None => (),
    }
    if let Some(stroke) = &mut container.stroke {
        scale_stroke(stroke, factor)?;
    }
    Some(())
}

fn scale_stroke(stroke: &mut PenStroke, factor: f64) -> Option<()> {
    let scale = |v: &mut f32| {
        *v = checked(f64::from(*v) * factor)? as f32;
        Some(())
    };
    match &mut stroke.thickness {
        StrokeThickness::Uniform(v) => scale(v)?,
        StrokeThickness::PerSide(sides) => {
            for v in sides {
                scale(v)?;
            }
        }
        StrokeThickness::Sided(s) => {
            for v in [&mut s.top, &mut s.right, &mut s.bottom, &mut s.left]
                .into_iter()
                .flatten()
            {
                scale(v)?;
            }
        }
    }
    if let Some(dashes) = &mut stroke.dash_pattern {
        for dash in dashes {
            scale(dash)?;
        }
    }
    if let Some(offset) = &mut stroke.dash_offset {
        scale(offset)?;
    }
    Some(())
}

#[cfg(test)]
#[path = "selection_scale_tests.rs"]
mod tests;
