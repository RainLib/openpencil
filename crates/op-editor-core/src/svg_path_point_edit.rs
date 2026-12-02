//! Editor-only control session for a `d`-backed Path. The document and its
//! renderer keep using ordinary SVG path data throughout the session.

use std::sync::Arc;

use glam::{DMat2, DVec2};
use jian_ops_schema::{
    node::{PathNode, PenNode},
    sizing::SizingBehavior,
};

use crate::svg_path_data::{edit_geometry::Geometry, SvgPathBounds};
use crate::walkers::find_node_mut;
use crate::{DocRect, EditorSnapshot, EditorState, NodeId, Tool};

pub use crate::svg_path_data::edit_geometry::SvgPathControl;

#[derive(Clone, Debug)]
pub struct SvgPathPointEdit {
    pub node_id: NodeId,
    pub selected_anchor: Option<usize>,
    shape: Shape,
    drag: Option<Box<Drag>>,
}

#[derive(Clone, Debug)]
struct Shape {
    source: Arc<str>,
    geometry: Arc<Geometry>,
}

#[derive(Clone, Debug)]
struct Drag {
    control: SvgPathControl,
    start: DVec2,
    untransform: DMat2,
    own_basis: DMat2,
    projection: SvgPathProjection,
    original: Shape,
    authored: AuthoredBox,
    history: EditorSnapshot,
}

#[derive(Clone, Debug, PartialEq)]
struct AuthoredBox {
    position: [Option<f64>; 2],
    size: [Option<SizingBehavior>; 2],
}

impl AuthoredBox {
    fn read(path: &PathNode) -> Self {
        Self {
            position: [path.base.x, path.base.y],
            size: [path.width.clone(), path.height.clone()],
        }
    }

    fn write(self, path: &mut PathNode) {
        [path.base.x, path.base.y] = self.position;
        [path.width, path.height] = self.size;
    }
}

/// SVG-local to unrotated scene coordinates, matching the tight path fit in
/// the native Skia renderer and Web CanvasKit bridge.
#[derive(Clone, Copy, Debug)]
pub struct SvgPathProjection {
    origin: DVec2,
    offset: DVec2,
    size: DVec2,
    scale: DVec2,
}

impl SvgPathProjection {
    // Renderers translate a degenerate SVG axis instead of upscaling it.
    const FIT_EPSILON: f64 = 0.01;

    fn new(bounds: SvgPathBounds, rect: DocRect) -> Option<Self> {
        let origin = DVec2::new(rect.x, rect.y);
        let size = DVec2::new(rect.w, rect.h);
        if !origin.is_finite() || !size.is_finite() {
            return None;
        }
        let (offset, scale) = if size.min_element() > 0.0 {
            let axis = |authored, span| {
                if span > Self::FIT_EPSILON {
                    authored / span
                } else {
                    1.0
                }
            };
            (
                DVec2::new(bounds.x, bounds.y),
                DVec2::new(axis(size.x, bounds.w), axis(size.y, bounds.h)),
            )
        } else {
            (DVec2::ZERO, DVec2::ONE)
        };
        Some(Self {
            origin,
            offset,
            size,
            scale,
        })
    }

    pub fn point(self, local: DVec2) -> DVec2 {
        self.origin + (local - self.offset) * self.scale
    }

    fn refit(
        self,
        authored: &AuthoredBox,
        own_basis: DMat2,
        bounds: SvgPathBounds,
    ) -> Option<AuthoredBox> {
        let span = DVec2::new(bounds.w, bounds.h);
        let size = DVec2::from_array(std::array::from_fn(|i| {
            if span[i] > Self::FIT_EPSILON {
                span[i] * self.scale[i]
            } else {
                // Keep a positive fit rect for lines with a collapsed axis.
                // Both backends then translate that axis without scaling it.
                if self.size[i] > 0.0 {
                    self.size[i]
                } else {
                    1.0
                }
            }
        }));
        let lo = self.point(DVec2::new(bounds.x, bounds.y));
        let center_delta = (lo - self.origin) + (size - self.size) * 0.5;
        // The new selection box moves the rotation/flip pivot. Offset its
        // translation so controls that did not move stay fixed on the canvas.
        let origin_delta = (lo - self.origin) + (own_basis * center_delta - center_delta);
        let mut next = authored.clone();
        for i in 0..2 {
            if origin_delta[i].abs() > 1e-9 {
                next.position[i] = Some(authored.position[i].unwrap_or(0.0) + origin_delta[i]);
            }
            if (size[i] - self.size[i]).abs() > 1e-9 {
                next.size[i] = Some(SizingBehavior::Number(size[i]));
            }
        }
        (size.as_vec2().is_finite()
            && next
                .position
                .into_iter()
                .flatten()
                .all(|n| (n as f32).is_finite()))
        .then_some(next)
    }
}

impl SvgPathPointEdit {
    pub fn anchors(&self) -> &[DVec2] {
        self.shape.geometry.anchors()
    }

    pub fn selected_handles(&self) -> impl Iterator<Item = (SvgPathControl, DVec2)> + '_ {
        self.selected_anchor
            .into_iter()
            .flat_map(|anchor| self.shape.geometry.handles(anchor))
    }

    pub fn projection(&self, rect: DocRect) -> Option<SvgPathProjection> {
        SvgPathProjection::new(self.shape.geometry.bounds, rect)
    }

    /// The canvas only needs the current control geometry, not its pending
    /// drag/history. Retain the immutable geometry behind an Arc.
    pub fn for_paint(&self) -> Self {
        Self {
            node_id: self.node_id.clone(),
            selected_anchor: self.selected_anchor,
            shape: self.shape.clone(),
            drag: None,
        }
    }
}

impl EditorState {
    pub(crate) fn prepare_selection_change(&mut self) {
        self.finish_svg_path_point_edit();
        self.browser_selection_changed();
    }

    fn selected_d_path(&self) -> Option<&PathNode> {
        if self.tool != Tool::Select
            || self.ui.pen_in_progress.is_some()
            || self.read_only_canvas()
            || self.editor_ui.works_reader_visible()
            || self.selection_count() != 1
            || !self.is_editable(&self.selection.anchor)
        {
            return None;
        }
        let PenNode::Path(path) = self.selected_node()? else {
            return None;
        };
        (path.anchors.as_ref().is_none_or(Vec::is_empty)
            && path.d.as_deref().is_some_and(|d| !d.trim().is_empty()))
        .then_some(path)
    }

    /// Cheap structural check for the first click of a possible double-click.
    /// Geometry is parsed only when the gesture actually enters the mode.
    pub fn has_selected_d_path(&self) -> bool {
        self.selected_d_path().is_some()
    }

    pub fn svg_path_point_edit(&self) -> Option<&SvgPathPointEdit> {
        let edit = self.ui.svg_path_point_edit.as_ref()?;
        (edit.node_id == self.selection.anchor
            && self.selected_d_path()?.d.as_deref() == Some(edit.shape.source.as_ref()))
        .then_some(edit)
    }

    /// Enter without changing the document, its revision, or the undo stack.
    pub fn begin_svg_path_point_edit(&mut self) -> bool {
        if self.svg_path_point_edit().is_some() {
            return true;
        }
        let Some(source) = self.selected_d_path().and_then(|p| p.d.as_deref()) else {
            return false;
        };
        let Some(geometry) = Geometry::parse(source) else {
            return false;
        };
        self.ui.svg_path_point_edit = Some(SvgPathPointEdit {
            node_id: self.selection.anchor.clone(),
            selected_anchor: None,
            shape: Shape {
                source: Arc::from(source),
                geometry: Arc::new(geometry),
            },
            drag: None,
        });
        self.editor_ui.last_canvas_click = None;
        self.editor_ui.canvas_hover_node = None;
        true
    }

    pub fn clear_svg_path_point_selection(&mut self) {
        if let Some(edit) = self.ui.svg_path_point_edit.as_mut() {
            edit.selected_anchor = None;
        }
    }

    pub fn begin_svg_path_control_drag(
        &mut self,
        control: SvgPathControl,
        point: DVec2,
        rect: DocRect,
        world_basis: DMat2,
        own_basis: DMat2,
    ) -> Option<()> {
        let edit = self.svg_path_point_edit()?;
        let selected_anchor = edit.shape.geometry.control_anchor(control)?;
        let drag = Drag {
            control,
            start: point,
            untransform: world_basis.transpose(),
            own_basis,
            projection: edit.projection(rect)?,
            original: edit.shape.clone(),
            authored: AuthoredBox::read(self.selected_d_path()?),
            history: self.snapshot_for_history(),
        };
        let edit = self.ui.svg_path_point_edit.as_mut()?;
        edit.selected_anchor = Some(selected_anchor);
        edit.drag = Some(Box::new(drag));
        Some(())
    }

    pub fn svg_path_control_drag_active(&self) -> bool {
        self.svg_path_point_edit()
            .is_some_and(|edit| edit.drag.is_some())
    }

    pub fn move_svg_path_control(&mut self, point: DVec2) -> bool {
        let Some(edit) = self.svg_path_point_edit() else {
            return false;
        };
        let Some(drag) = edit.drag.as_ref() else {
            return false;
        };
        let world_delta = point - drag.start;
        if !world_delta.is_finite() {
            return false;
        }
        let (shape, authored) = if world_delta.length() * f64::from(self.viewport.zoom) <= 0.75 {
            (drag.original.clone(), drag.authored.clone())
        } else {
            let mut geometry = (*drag.original.geometry).clone();
            let delta = (drag.untransform * world_delta) / drag.projection.scale;
            if !delta.as_vec2().is_finite() {
                return false;
            }
            geometry.move_control(drag.control, delta);
            let Some(data) = geometry.path_data() else {
                return false;
            };
            let Some(authored) =
                drag.projection
                    .refit(&drag.authored, drag.own_basis, geometry.bounds)
            else {
                return false;
            };
            (
                Shape {
                    source: Arc::from(data),
                    geometry: Arc::new(geometry),
                },
                authored,
            )
        };
        if shape.source == edit.shape.source {
            return false;
        }
        let id = edit.node_id.clone();
        let Some(PenNode::Path(path)) = find_node_mut(self.active_children_mut(), &id) else {
            return false;
        };
        path.d = Some(shape.source.to_string());
        authored.write(path);
        if let Some(edit) = self.ui.svg_path_point_edit.as_mut() {
            edit.shape = shape;
        }
        self.mark_document_changed();
        true
    }

    /// A press/release or a drag back to the starting point commits nothing.
    pub fn release_svg_path_control(&mut self) -> bool {
        let Some(edit) = self.ui.svg_path_point_edit.as_mut() else {
            return false;
        };
        let Some(drag) = edit.drag.take() else {
            return false;
        };
        if edit.shape.source != drag.original.source {
            self.history_push_past(drag.history);
        }
        true
    }

    pub fn finish_svg_path_point_edit(&mut self) -> bool {
        self.release_svg_path_control();
        self.ui.svg_path_point_edit.take().is_some()
    }
}

#[cfg(test)]
#[path = "svg_path_point_edit_tests.rs"]
mod tests;
