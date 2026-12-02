//! A Scale gesture is one uniform transform, not a series of Move resize edits.
//! The same validated replacement can be used in an isolated paint draft or
//! applied as one history transaction. Nothing in a rejected subtree is edited.

use crate::geometry::union_of;
use crate::pen_node_ext::PenNodeExt;
use crate::walkers::{find_node, find_node_mut, find_parent_and_index};
use crate::{own_bounds, DocRect, EditorState, NodeId};
use jian_ops_schema::node::PenNode;

mod inspector;
mod node;
pub use inspector::{ScaleButton, ScaleField, ScaleInspector, ScalePivot, SCALE_PRESETS};
use node::{authored_box, scale_node, supports_node, supports_parent_plane};

/// A point in the selected rectangle, expressed in fractions of its size.
/// Pointer handles use the opposing corner or side midpoint, and a discrete
/// action can use the same seam for a 3×3 anchor (including the center).
#[derive(Debug, Clone, Copy)]
pub struct ScaleAnchor {
    pub x: f64,
    pub y: f64,
}

/// A proportional pointer transform can cross either of its pinned axes.
/// Its ink and dimensions still scale by the positive magnitude.
#[derive(Debug, Clone, Copy)]
pub struct ScalePointerTransform {
    pub factor: f64,
    pub anchor: ScaleAnchor,
    pub flip_x: bool,
    pub flip_y: bool,
}

/// The source of truth at press time. An edit, page switch, replacement or
/// different selection invalidates the gesture rather than replaying over it.
#[derive(Debug, Clone)]
pub struct ScaleSelection {
    selection: Vec<NodeId>,
    targets: Vec<ScaleTarget>,
    generation: u64,
    revision: u64,
    page: usize,
    bounds: DocRect,
}

#[derive(Debug, Clone)]
struct ScaleTarget {
    id: NodeId,
    rect: DocRect,
    origin: (f64, f64),
    radians: f64,
}

#[derive(Debug)]
pub struct ScaleEdit {
    source: ScaleSelection,
    replacements: Vec<(NodeId, PenNode)>,
    handle_geometry: (DocRect, f64),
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
        for root in scale_roots(state)? {
            let mut rect = layout(root.id)?;
            // A free group may derive its box from offset descendants.
            // Its visual bounds are not necessarily its authored origin.
            if !matches!(root.node, PenNode::Group(_)) || authored_box(root.node) {
                (rect.x, rect.y) = root.position;
            }
            if authored_box(root.node) {
                let authored = own_bounds(root.node);
                (rect.w, rect.h) = (authored.w, authored.h);
            }
            if !valid_bounds(rect) {
                return None;
            }
            let radians = root.node.base().rotation.unwrap_or(0.0).to_radians();
            targets.push(ScaleTarget {
                id: root.id.clone(),
                rect,
                origin: root.position,
                radians,
            });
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
        })
    }

    pub fn bounds(&self) -> DocRect {
        self.bounds
    }

    /// The inspector displays the AABB, while a single rotated object's
    /// pointer grips follow its local axes. Multi-selection uses the union.
    pub fn handle_geometry(&self) -> (DocRect, f64) {
        match self.targets.as_slice() {
            [target] if self.selection.len() == 1 => (target.rect, target.radians),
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
        self.prepare_with_axes(
            state,
            scale_without_flip(factor, anchor),
            (self.bounds, 0.0),
        )
    }

    pub fn prepare_from_handle(
        &self,
        state: &EditorState,
        factor: f64,
        anchor: ScaleAnchor,
    ) -> Option<ScaleEdit> {
        self.prepare_pointer(state, scale_without_flip(factor, anchor))
    }

    pub fn prepare_pointer(
        &self,
        state: &EditorState,
        transform: ScalePointerTransform,
    ) -> Option<ScaleEdit> {
        self.prepare_with_axes(state, transform, self.handle_geometry())
    }

    fn prepare_with_axes(
        &self,
        state: &EditorState,
        transform: ScalePointerTransform,
        (axes, radians): (DocRect, f64),
    ) -> Option<ScaleEdit> {
        let ScalePointerTransform {
            factor,
            anchor,
            flip_x,
            flip_y,
        } = transform;
        if !self.current(state)
            || !factor.is_finite()
            || factor <= 0.0
            || (factor == 1.0 && !flip_x && !flip_y)
            || !(0.0..=1.0).contains(&anchor.x)
            || !(0.0..=1.0).contains(&anchor.y)
        {
            return None;
        }
        let (sin, cos) = radians.sin_cos();
        let dx = axes.w * (anchor.x - 0.5);
        let dy = axes.h * (anchor.y - 0.5);
        let (cx, cy) = center(axes);
        let px = cx + dx * cos - dy * sin;
        let py = cy + dx * sin + dy * cos;
        let sx = if flip_x { -factor } else { factor };
        let sy = if flip_y { -factor } else { factor };
        let resized = |rect: DocRect| {
            let (x, y) = center(rect);
            let (x, y) = (x - px, y - py);
            let tx = (x * cos + y * sin) * sx;
            let ty = (y * cos - x * sin) * sy;
            let (w, h) = (rect.w * factor, rect.h * factor);
            DocRect {
                x: px + tx * cos - ty * sin - w * 0.5,
                y: py + tx * sin + ty * cos - h * 0.5,
                w,
                h,
            }
        };
        let mut replacements = Vec::with_capacity(self.targets.len());
        let mut world = Vec::with_capacity(self.targets.len());
        let mut single = None;
        for target in &self.targets {
            let rect = resized(target.rect);
            if !valid_bounds(rect) {
                return None;
            }
            let angle = if flip_x != flip_y {
                2.0 * radians - target.radians
            } else {
                target.radians
            };
            let delta = (
                rect.x - target.rect.x + (target.origin.0 - target.rect.x) * (factor - 1.0),
                rect.y - target.rect.y + (target.origin.1 - target.rect.y) * (factor - 1.0),
            );
            let mut node = find_node(state.active_children(), &target.id)?.clone();
            scale_node(&mut node, factor, Some(delta))?;
            let base = node.base_mut();
            if angle != target.radians {
                base.rotation = Some(angle.to_degrees());
            }
            if flip_x {
                base.flip_x = Some(!base.flip_x.unwrap_or_default());
            }
            if flip_y {
                base.flip_y = Some(!base.flip_y.unwrap_or_default());
            }
            replacements.push((target.id.clone(), node));
            world.push(rotated_bounds(rect, angle));
            single = Some((rect, angle));
        }
        let union = union_of(world.into_iter());
        if !valid_bounds(union) {
            return None;
        }
        let handle_geometry = if self.selection.len() == 1 {
            single?
        } else {
            (union, 0.0)
        };
        Some(ScaleEdit {
            source: self.clone(),
            replacements,
            handle_geometry,
        })
    }
}

impl ScaleEdit {
    pub fn handle_geometry(&self) -> (DocRect, f64) {
        self.handle_geometry
    }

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

fn scale_without_flip(factor: f64, anchor: ScaleAnchor) -> ScalePointerTransform {
    ScalePointerTransform {
        factor,
        anchor,
        flip_x: false,
        flip_y: false,
    }
}

fn center(rect: DocRect) -> (f64, f64) {
    (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5)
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
        .gate_document_action(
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

fn fits_scene(v: f64) -> bool {
    (v as f32).is_finite()
}

fn checked(v: f64) -> Option<f64> {
    fits_scene(v).then_some(v)
}

#[cfg(test)]
#[path = "selection_scale_tests.rs"]
mod tests;
