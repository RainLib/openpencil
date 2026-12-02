//! The same single-selection rotation gesture for native and web.

use super::canvas_viewport::{rotation_corner_at_point, selection_handle_geometry};
use crate::layout_scene::LayoutScene;
use crate::{Point2D, Rect};
use op_editor_core::collab_gate::{CollabDocumentMutation, CollabEditSource, CollabGateAction};
use op_editor_core::{EditorState, NodeId, Tool, Viewport};

const SNAP_RADIANS: f32 = std::f32::consts::PI / 12.0;

#[derive(Debug)]
pub struct RotationDrag {
    target: NodeId,
    generation: u64,
    page: usize,
    tool: Tool,
    viewport: Viewport,
    center: Point2D,
    press: Point2D,
    start_rotation: f32,
    last_rotation: f32,
    started: bool,
}

impl RotationDrag {
    pub fn capture(
        state: &EditorState,
        scene: &LayoutScene,
        canvas: Rect,
        press: Point2D,
    ) -> Option<Self> {
        rotation_corner_at_point(canvas, scene, state, press)?;
        let node = scene.active_page()?.find(state.selection.anchor.as_str())?;
        let (bounds, angle) = selection_handle_geometry(scene, state, node)?;
        let center = canvas.origin
            + Point2D::new(state.viewport.pan_x, state.viewport.pan_y)
            + (bounds.origin + bounds.size * 0.5) * state.viewport.zoom;
        let drag = Self::new(state, center, press, angle);
        drag.current(state).then_some(drag)
    }

    pub fn new(state: &EditorState, center: Point2D, press: Point2D, rotation: f32) -> Self {
        Self {
            target: state.selection.anchor.clone(),
            generation: state.document_generation(),
            page: state.ui.active_page_index,
            tool: state.tool,
            viewport: state.viewport,
            center,
            press,
            start_rotation: rotation,
            last_rotation: rotation,
            started: false,
        }
    }

    pub fn current(&self, state: &EditorState) -> bool {
        state.tool == self.tool
            && state.tool.is_selection()
            && !state.editor_ui.preview.mode
            && self.viewport == state.viewport
            && self.generation == state.document_generation()
            && self.page == state.ui.active_page_index
            && state.selection_count() == 1
            && self.target.is_real()
            && self.target == state.selection.anchor
            && state.is_editable(&self.target)
            && state
                .gate_document_action(
                    CollabGateAction::Document(CollabDocumentMutation::NodeProperty(
                        op_editor_core::CollabNodeField::Rotation,
                    )),
                    CollabEditSource::User,
                )
                .is_ok()
    }

    pub fn apply(&mut self, state: &mut EditorState, point: Point2D, shift: bool) -> Option<f32> {
        if !self.current(state) || !point.is_finite() || (!self.started && point == self.press) {
            return None;
        }
        let v = point - self.center;
        let p = self.press - self.center;
        if v == Point2D::ZERO {
            return None;
        }
        let delta = v.y.atan2(v.x) - p.y.atan2(p.x);
        let mut rotation = self.start_rotation + delta;
        if shift {
            rotation = (rotation / SNAP_RADIANS).round() * SNAP_RADIANS;
        }
        if (rotation - self.last_rotation).abs() <= f32::EPSILON {
            return None;
        }
        if !self.started {
            state.commit_history();
            self.started = true;
        }
        state.set_selected_rotation(rotation);
        self.last_rotation = rotation;
        Some(rotation)
    }
}
