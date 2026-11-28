//! Axis-specific Move resize and translation of a plain root selection.
//!
//! Geometry comes from the caller's layout scene. A frozen source makes a
//! pointer gesture independent of its intermediate layouts and rounding.

use crate::collab_gate::{
    CollabDocumentMutation as Mutation, CollabEditSource, CollabGateAction,
    CollabUnsupportedFeature,
};
use crate::geometry::union_of;
use crate::{DocRect, EditorState, NodeId, PenNodeExt, Tool};
use jian_ops_schema::node::container::LayoutMode;
use jian_ops_schema::node::text::{TextContent, TextGrowth};
use jian_ops_schema::node::PenNode;
use jian_ops_schema::sizing::{SizeLimits, SizingBehavior};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovingEdge {
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveOperation {
    Translate,
    Resize {
        x: Option<MovingEdge>,
        y: Option<MovingEdge>,
    },
}

struct Root<'a> {
    id: &'a NodeId,
    index: usize,
    node: &'a PenNode,
    bounds: DocRect,
}

struct Target {
    id: NodeId,
    index: usize,
    original: PenNode,
    bounds: DocRect,
}

pub struct MoveSelection {
    targets: Vec<Target>,
    bounds: DocRect,
    generation: u64,
    revision: u64,
    page: usize,
    resize_mutation: Mutation,
    deselected_while_held: bool,
}

pub struct MoveSelectionEdit {
    replacements: Vec<(usize, PenNode)>,
}

fn valid_numeric(v: f64) -> bool {
    (v as f32).is_finite()
}

fn explicit_size(size: &Option<SizingBehavior>) -> bool {
    matches!(size, Some(SizingBehavior::Number(n)) if valid_numeric(*n) && (*n as f32) > 0.0)
}

fn valid_bounds(box_: DocRect) -> bool {
    (box_.w as f32) > 0.0
        && (box_.h as f32) > 0.0
        && [
            box_.x,
            box_.y,
            box_.w,
            box_.h,
            box_.x + box_.w,
            box_.y + box_.h,
        ]
        .into_iter()
        .all(valid_numeric)
}

fn supports_root(node: &PenNode) -> bool {
    let base = node.base();
    base.visible != Some(false)
        && base.locked != Some(true)
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
        && base.rotation.is_none_or(|r| r == 0.0)
        && base.x.is_none_or(valid_numeric)
        && base.y.is_none_or(valid_numeric)
        && base.pin != Some(true)
        && base.constraints.is_none()
        && base.mask_type.is_none()
        && base.transition.is_none()
        && base.animations.as_ref().is_none_or(Vec::is_empty)
        && node.children().is_none_or(|children| children.is_empty())
        && match node {
            PenNode::Rectangle(n) => {
                n.bindings.is_none()
                    && matches!(n.container.layout, None | Some(LayoutMode::None))
                    && n.container.limits == SizeLimits::default()
                    && explicit_size(&n.container.width)
                    && explicit_size(&n.container.height)
            }
            PenNode::Text(n) => {
                n.bindings.is_none()
                    && n.limits == SizeLimits::default()
                    && matches!(&n.content, TextContent::Plain(text) if !text.trim().is_empty())
                    && match n.text_growth {
                        None | Some(TextGrowth::Auto) => n.width.is_none() && n.height.is_none(),
                        Some(TextGrowth::FixedWidth) => {
                            explicit_size(&n.width) && n.height.is_none()
                        }
                        Some(TextGrowth::FixedWidthHeight) => {
                            explicit_size(&n.width) && explicit_size(&n.height)
                        }
                    }
            }
            _ => false,
        }
}

fn canvas_active(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    state.tool == Tool::Select
        && ui.professional_canvas_visible()
        && !ui.preserve_authored_geometry
        && !ui.comments.mode
        && ui.image_crop_editing.is_none()
        && state.ui.text_editing.is_none()
        && state.ui.pen_in_progress.is_none()
}

fn allowed(state: &EditorState, resize_mutation: Mutation) -> bool {
    [Mutation::NodeMove, resize_mutation].into_iter().all(|m| {
        state
            .editor_ui
            .collab
            .gate(CollabGateAction::Document(m), CollabEditSource::User)
            .is_ok()
    })
}

fn collect<'a>(
    state: &'a EditorState,
    mut layout: impl FnMut(&NodeId) -> Option<DocRect>,
) -> Option<(Vec<Root<'a>>, DocRect, Mutation)> {
    if !canvas_active(state) || state.selection_count() < 2 {
        return None;
    }
    let mut roots = Vec::with_capacity(state.selection_count());
    let mut resize_mutation = Mutation::NodePropertyBatch;
    for id in &state.selection.set {
        if !id.is_real() || state.components.find_by_id(id).is_some() {
            return None;
        }
        let (index, node) = state
            .active_children()
            .iter()
            .enumerate()
            .find(|(_, node)| node.id_str() == id.as_str())?;
        if !supports_root(node) {
            return None;
        }
        if matches!(node, PenNode::Text(_)) {
            // Intrinsic resize can change the authored text sizing policy,
            // which is not a propagated collaboration property.
            resize_mutation = Mutation::Unsupported(CollabUnsupportedFeature::Typography);
        }
        let bounds = layout(id).filter(|r| valid_bounds(*r))?;
        roots.push(Root {
            id,
            index,
            node,
            bounds,
        });
    }
    let bounds = union_of(roots.iter().map(|r| r.bounds));
    (valid_bounds(bounds) && allowed(state, resize_mutation)).then_some((
        roots,
        bounds,
        resize_mutation,
    ))
}

/// Shared paint and hit eligibility. The layout adapter must return only
/// visible root boxes. This query does not clone nodes or freeze editor state.
pub fn resolved_bounds(
    state: &EditorState,
    layout: impl FnMut(&NodeId) -> Option<DocRect>,
) -> Option<DocRect> {
    collect(state, layout).map(|(_, bounds, _)| bounds)
}

impl MoveSelection {
    pub fn capture(
        state: &EditorState,
        layout: impl FnMut(&NodeId) -> Option<DocRect>,
    ) -> Option<Self> {
        let (roots, bounds, resize_mutation) = collect(state, layout)?;
        Some(Self {
            targets: roots
                .into_iter()
                .map(|r| Target {
                    id: r.id.clone(),
                    index: r.index,
                    original: r.node.clone(),
                    bounds: r.bounds,
                })
                .collect(),
            bounds,
            generation: state.document_generation(),
            revision: state.document_revision(),
            page: state.ui.active_page_index,
            resize_mutation,
            deselected_while_held: false,
        })
    }

    pub fn bounds(&self) -> DocRect {
        self.bounds
    }

    pub fn current(&self, state: &EditorState) -> bool {
        let selection_matches = if self.deselected_while_held {
            state.selection.is_empty()
        } else {
            self.targets.len() == state.selection_count()
                && self.targets.iter().all(|t| state.is_selected(&t.id))
        };
        canvas_active(state)
            && allowed(state, self.resize_mutation)
            && self.generation == state.document_generation()
            && self.revision == state.document_revision()
            && self.page == state.ui.active_page_index
            && selection_matches
            && self
                .targets
                .iter()
                .all(|t| state.active_children().get(t.index) == Some(&t.original))
    }

    pub fn deselected_while_held(&self) -> bool {
        self.deselected_while_held
    }

    /// Only the owning gesture can keep using its frozen targets after clearing
    /// selection. An unrelated deselection still invalidates an ordinary capture.
    /// The history snapshot is taken at commit, after this view-only change.
    pub fn deselect_while_held(&mut self, state: &mut EditorState) -> bool {
        if !self.current(state) {
            return false;
        }
        if !self.deselected_while_held {
            state.deselect_all();
            self.deselected_while_held = true;
        }
        true
    }

    pub fn prepare(
        &self,
        state: &EditorState,
        operation: MoveOperation,
        delta: (f64, f64),
        shift: bool,
    ) -> Option<MoveSelectionEdit> {
        if !self.current(state) || !(valid_numeric(delta.0) && valid_numeric(delta.1)) {
            return None;
        }
        let mut replacements = Vec::with_capacity(self.targets.len());
        let resize = match operation {
            MoveOperation::Translate => None,
            MoveOperation::Resize { x, y } => Some(self.resize_axes(x, y, delta, shift)),
        };
        for t in &self.targets {
            let mut node = t.original.clone();
            let (dx, dy) = if let Some((x, y)) = resize {
                let size = |v: f64| -> Option<SizingBehavior> {
                    let n = v.round().max(1.0);
                    valid_numeric(n).then_some(SizingBehavior::Number(n))
                };
                let w = x.changed().then(|| size(t.bounds.w * x.factor));
                let h = y.changed().then(|| size(t.bounds.h * y.factor));
                if w.as_ref().is_some_and(Option::is_none)
                    || h.as_ref().is_some_and(Option::is_none)
                {
                    return None;
                }
                apply_size(&mut node, w.flatten(), h.flatten(), || size(t.bounds.w))?;
                (x.displacement(t.bounds.x), y.displacement(t.bounds.y))
            } else {
                delta
            };
            let base = node.base_mut();
            if dx != 0.0 {
                let value = base.x.unwrap_or_default() + dx;
                base.x = Some(value).filter(|v| valid_numeric(*v));
                base.x?;
            }
            if dy != 0.0 {
                let value = base.y.unwrap_or_default() + dy;
                base.y = Some(value).filter(|v| valid_numeric(*v));
                base.y?;
            }
            if node != t.original {
                replacements.push((t.index, node));
            }
        }
        (!replacements.is_empty()).then_some(MoveSelectionEdit { replacements })
    }

    fn resize_axes(
        &self,
        x: Option<MovingEdge>,
        y: Option<MovingEdge>,
        delta: (f64, f64),
        shift: bool,
    ) -> (Axis, Axis) {
        let mut x = Axis::new(x, self.bounds.x, self.bounds.w, delta.0);
        let mut y = Axis::new(y, self.bounds.y, self.bounds.h, delta.1);
        if shift {
            match (x.active, y.active) {
                (true, true) => {
                    // The larger ratio encloses the pointer, including shrink.
                    let factor = x.factor.max(y.factor);
                    x.factor = factor;
                    y.factor = factor;
                }
                (true, false) => y = Axis::centered(self.bounds.y, self.bounds.h, x.factor),
                (false, true) => x = Axis::centered(self.bounds.x, self.bounds.w, y.factor),
                (false, false) => {}
            }
        }
        (x, y)
    }

    pub fn preview_roots(
        &self,
        state: &EditorState,
        edit: &MoveSelectionEdit,
    ) -> Option<Vec<PenNode>> {
        if !self.current(state) {
            return None;
        }
        let mut roots = state.active_children().to_vec();
        for (index, node) in &edit.replacements {
            roots[*index] = node.clone();
        }
        Some(roots)
    }

    pub fn commit(self, state: &mut EditorState, edit: MoveSelectionEdit) -> bool {
        if !self.current(state) {
            return false;
        }
        let before = state.snapshot_for_history();
        let roots = state.active_children_mut();
        for (index, node) in edit.replacements {
            roots[index] = node;
        }
        state.history_push_past(before);
        true
    }
}

fn apply_size(
    node: &mut PenNode,
    w: Option<SizingBehavior>,
    h: Option<SizingBehavior>,
    original_width: impl FnOnce() -> Option<SizingBehavior>,
) -> Option<()> {
    match node {
        PenNode::Rectangle(n) => {
            if let Some(w) = w {
                n.container.width = Some(w);
            }
            if let Some(h) = h {
                n.container.height = Some(h);
            }
        }
        PenNode::Text(n) => {
            if let Some(w) = w {
                n.width = Some(w);
                if matches!(n.text_growth, None | Some(TextGrowth::Auto)) {
                    n.text_growth = Some(TextGrowth::FixedWidth);
                }
            }
            if let Some(h) = h {
                if n.width.is_none() {
                    n.width = Some(original_width()?);
                }
                n.height = Some(h);
                n.text_growth = Some(TextGrowth::FixedWidthHeight);
            }
        }
        _ => return None,
    }
    Some(())
}

#[derive(Clone, Copy)]
struct Axis {
    active: bool,
    anchor: f64,
    factor: f64,
}

impl Axis {
    fn centered(start: f64, size: f64, factor: f64) -> Self {
        Self {
            active: true,
            anchor: start + size * 0.5,
            factor,
        }
    }

    fn new(edge: Option<MovingEdge>, start: f64, size: f64, delta: f64) -> Self {
        // Positive geometry only. Reflections are outside this gesture's scope.
        let minimum = size.min(1.0);
        let (anchor, factor) = match edge {
            Some(MovingEdge::Min) => (start + size, (size - delta).max(minimum) / size),
            Some(MovingEdge::Max) => (start, (size + delta).max(minimum) / size),
            None => (start, 1.0),
        };
        Self {
            active: edge.is_some(),
            anchor,
            factor,
        }
    }

    fn changed(&self) -> bool {
        self.active && self.factor != 1.0
    }

    fn displacement(&self, start: f64) -> f64 {
        (start - self.anchor) * (self.factor - 1.0)
    }
}

#[cfg(test)]
#[path = "selection_move_tests.rs"]
mod tests;
