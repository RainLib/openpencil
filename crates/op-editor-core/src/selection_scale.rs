//! A Scale gesture is one uniform transform, not a series of Move resize edits.
//! The same validated replacement can be used in an isolated paint draft or
//! applied as one history transaction. Nothing in a rejected subtree is edited.

use crate::pen_node_ext::PenNodeExt;
use crate::walkers::{find_node, find_node_mut, find_parent_and_index};
use crate::{DocRect, EditorState, NodeId};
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
    target: NodeId,
    generation: u64,
    revision: u64,
    page: usize,
    bounds: DocRect,
}

#[derive(Debug)]
pub struct ScaleEdit {
    source: ScaleSelection,
    replacement: PenNode,
}

impl ScaleSelection {
    pub fn capture(state: &EditorState, bounds: DocRect) -> Option<Self> {
        if ![bounds.x, bounds.y, bounds.w, bounds.h]
            .into_iter()
            .all(fits_scene)
            || bounds.w <= 0.0
            || bounds.h <= 0.0
            || !can_scale_selection(state)
        {
            return None;
        }
        Some(Self {
            target: state.selection.anchor.clone(),
            generation: state.document_generation(),
            revision: state.document_revision(),
            page: state.ui.active_page_index,
            bounds,
        })
    }

    pub fn bounds(&self) -> DocRect {
        self.bounds
    }

    pub fn current(&self, state: &EditorState) -> bool {
        state.document_revision() == self.revision && self.same_target(state)
    }

    fn same_target(&self, state: &EditorState) -> bool {
        state.document_generation() == self.generation
            && state.ui.active_page_index == self.page
            && state.selection_count() == 1
            && state.selection.anchor == self.target
    }

    /// Build a detached edit. A unit factor returns no edit and leaves both
    /// history stacks alone. The anchor's absolute position stays fixed.
    pub fn prepare(
        &self,
        state: &EditorState,
        factor: f64,
        anchor: ScaleAnchor,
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
        let mut replacement = state.selected_node()?.clone();
        scale_node(
            &mut replacement,
            factor,
            Some((
                self.bounds.w * anchor.x * (1.0 - factor),
                self.bounds.h * anchor.y * (1.0 - factor),
            )),
        )?;
        Some(ScaleEdit {
            source: self.clone(),
            replacement,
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
        *find_node_mut(&mut roots, &self.source.target)? = self.replacement.clone();
        Some(roots)
    }

    pub fn commit(self, state: &mut EditorState) -> bool {
        if !self.source.current(state) || !can_scale_selection(state) {
            return false;
        }
        // Capture the ordinary undo snapshot once, immediately before writing.
        // Validation above requires this same real authored node to exist.
        let before = state.snapshot_for_history();
        let Some(node) = find_node_mut(state.active_children_mut(), &self.source.target) else {
            return false;
        };
        if *node == self.replacement {
            return false;
        }
        *node = self.replacement;
        state.history_push_past(before);
        true
    }
}

/// Scale has no partial fallback to Move resize. Withhold its handles on a
/// selection whose authored geometry cannot be transformed as a unit.
pub fn can_scale_selection(state: &EditorState) -> bool {
    use crate::collab_gate::{
        CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUnsupportedFeature,
    };
    if state
        .editor_ui
        .collab
        .gate(
            CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                CollabUnsupportedFeature::BulkWrite,
            )),
            CollabEditSource::User,
        )
        .is_err()
    {
        return false;
    }
    let roots = state.active_children();
    let target = &state.selection.anchor;
    if state.selection_count() != 1 || !state.is_editable(target) {
        return false;
    }
    let Some(node) = state.selected_node() else {
        return false;
    };
    if !supports_node(node) {
        return false;
    }
    let mut cursor = target.clone();
    while let Some((Some(id), _)) = find_parent_and_index(roots, &cursor) {
        let Some(parent) = find_node(roots, &id) else {
            return false;
        };
        if !base_supported(parent) || parent.base().visible == Some(false) {
            return false;
        }
        // Parent bounds and origin must not depend on this child's size.
        let container = match parent {
            PenNode::Frame(n) if n.reusable != Some(true) && n.bindings.is_none() => &n.container,
            PenNode::Rectangle(n) if n.bindings.is_none() => &n.container,
            _ => return false,
        };
        if !free_fixed(container) {
            return false;
        }
        cursor = id;
    }
    true
}

fn base_supported(node: &PenNode) -> bool {
    let b = node.base();
    b.locked != Some(true)
        && b.flip_x != Some(true)
        && b.flip_y != Some(true)
        && b.rotation.is_none_or(|r| r == 0.0)
        && b.constraints.is_none()
        && b.pin != Some(true)
        && b.mask_type.is_none()
        && b.animations.as_ref().is_none_or(Vec::is_empty)
        && b.transition.is_none()
        && b.x.is_none_or(fits_scene)
        && b.y.is_none_or(fits_scene)
}

fn supports_node(node: &PenNode) -> bool {
    base_supported(node)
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
            .is_none_or(|children| children.iter().all(supports_node))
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
