//! Canvas Scale pointer handling shared by both hosts.

use super::SelectionHandle;
use crate::layout_scene::LayoutScene;
use crate::{Point2D, Rect};
use op_editor_core::selection_scale::{ScaleAnchor, ScaleEdit, ScaleSelection};
use op_editor_core::{DocRect, EditorState, Tool};
use op_pen_loader::SceneBuildCache;

#[derive(Debug)]
pub struct ScaleGesture {
    pub handle: SelectionHandle,
    source: ScaleSelection,
    start: Point2D,
    zoom: f32,
    factor: f64,
    draft: Option<ScaleEdit>,
}

/// Shared entry for handle drags and discrete factor/anchor controls.
pub fn capture(state: &EditorState, scene: &LayoutScene) -> Option<ScaleSelection> {
    let page = scene.active_page()?;
    ScaleSelection::capture(state, |id| {
        let node = page.find(id.as_str())?;
        let r = node.aggregate_bounds();
        (!node.hidden).then_some(DocRect {
            x: r.origin.x.into(),
            y: r.origin.y.into(),
            w: r.size.x.into(),
            h: r.size.y.into(),
        })
    })
}

impl ScaleGesture {
    pub fn begin(
        state: &EditorState,
        scene: &LayoutScene,
        canvas: Rect,
        start: Point2D,
    ) -> Option<Self> {
        if !scale_canvas_active(state) {
            return None;
        }
        let source = capture(state, scene)?;
        let handle = super::canvas_viewport::scale_handle_at_point(canvas, &source, state, start)?;
        Some(Self {
            handle,
            source,
            start,
            zoom: state.viewport.zoom.max(0.0001),
            factor: 1.0,
            draft: None,
        })
    }

    pub fn update(&mut self, state: &EditorState, point: Point2D) {
        let delta = (point - self.start) / self.zoom;
        self.draft = if scale_canvas_active(state) && delta.is_finite() {
            let (bounds, radians) = self.source.handle_geometry();
            let (sin, cos) = (radians as f32).sin_cos();
            let local = Point2D::new(delta.x * cos + delta.y * sin, delta.y * cos - delta.x * sin);
            let (factor, anchor) = factor_and_anchor(bounds, self.handle, local);
            self.factor = factor;
            self.source.prepare_from_handle(state, factor, anchor)
        } else {
            None
        };
    }

    pub fn preview(
        &self,
        state: &EditorState,
        scene_cache: &SceneBuildCache,
    ) -> Option<(LayoutScene, SceneBuildCache)> {
        if !scale_canvas_active(state) {
            return None;
        }
        scene_cache.scale_preview(state, self.draft.as_ref()?)
    }

    pub fn preview_factor(&self) -> Option<f64> {
        self.draft.as_ref().map(|_| self.factor)
    }

    pub fn commit(self, state: &mut EditorState) -> bool {
        if !scale_canvas_active(state) {
            return false;
        }
        let factor = state
            .ui
            .scale_inspector
            .source(state)
            .map(|_| state.ui.scale_inspector.applied_factor * self.factor);
        if !self.draft.is_some_and(|edit| edit.commit(state)) {
            return false;
        }
        if let Some(factor) = factor.filter(|f| f.is_finite() && *f > 0.0) {
            let revision = state.document_revision();
            state.ui.scale_inspector.remember_commit(factor, revision);
        }
        true
    }
}

fn scale_canvas_active(state: &EditorState) -> bool {
    state.tool == Tool::Scale && !state.editor_ui.home.visible && !state.editor_ui.preview.mode
}

fn factor_and_anchor(
    bounds: DocRect,
    handle: SelectionHandle,
    delta: Point2D,
) -> (f64, ScaleAnchor) {
    let x = if handle.moves_left_edge() { -1.0 } else { 1.0 };
    let y = if handle.moves_top_edge() { -1.0 } else { 1.0 };
    let w = handle
        .resizes_width()
        .then(|| 1.0 + x * f64::from(delta.x) / bounds.w);
    let h = handle
        .resizes_height()
        .then(|| 1.0 + y * f64::from(delta.y) / bounds.h);
    // Pen encloses the dragged point in the aspect-locked rectangle. For
    // a corner the larger ratio wins, even when both ratios are below 1.
    let factor = match (w, h) {
        (Some(w), Some(h)) => w.max(h),
        (Some(v), None) | (None, Some(v)) => v,
        (None, None) => 1.0,
    };
    let opposite = |moves_axis: bool, direction: f64| {
        if moves_axis {
            (1.0 - direction) / 2.0
        } else {
            0.5
        }
    };
    (
        factor.max(0.01),
        ScaleAnchor {
            x: opposite(w.is_some(), x),
            y: opposite(h.is_some(), y),
        },
    )
}

/// Each platform keeps its input tiers, paint and scheduling. These arms
/// single-source the Scale-specific capture, commit and cancel lifecycle.
#[macro_export]
macro_rules! impl_selection_scale_gesture {
    ($host:ty) => {
        $crate::impl_scale_inspector!($host);

        impl $host {
            fn start_scale_gesture(&mut self, canvas: $crate::Rect, x: f32, y: f32) -> bool {
                self.scale_gesture = $crate::widgets::selection_scale::ScaleGesture::begin(
                    &self.editor_state,
                    &self.layout_scene,
                    canvas,
                    $crate::Point2D::new(x, y),
                );
                if self.scale_gesture.is_some() {
                    self.editor_state.editor_ui.last_canvas_click = None;
                    return true;
                }
                false
            }

            pub fn update_scale_gesture(&mut self, x: f32, y: f32) -> bool {
                let Some(gesture) = self.scale_gesture.as_mut() else {
                    return false;
                };
                gesture.update(&self.editor_state, $crate::Point2D::new(x, y));
                self.editor_state.ui.scale_inspector.drag_factor = gesture.preview_factor();
                self.mark_dirty();
                true
            }

            fn release_scale_gesture(&mut self) -> bool {
                let Some(gesture) = self.scale_gesture.take() else {
                    return false;
                };
                self.editor_state.ui.scale_inspector.drag_factor = None;
                gesture.commit(&mut self.editor_state);
                self.mark_dirty();
                true
            }

            pub fn cancel_scale_gesture(&mut self) -> bool {
                if self.scale_gesture.take().is_none() {
                    return false;
                }
                self.editor_state.ui.scale_inspector.drag_factor = None;
                self.mark_dirty();
                true
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_uses_larger_corner_ratio_and_opposite_midpoint_for_an_edge() {
        let b = DocRect {
            x: 50.0,
            y: 30.0,
            w: 120.0,
            h: 80.0,
        };
        let corner = SelectionHandle::BottomRight;
        assert_eq!(factor_and_anchor(b, corner, Point2D::new(60., 10.)).0, 1.5);
        assert_eq!(
            factor_and_anchor(b, corner, Point2D::new(-60., -10.)).0,
            0.875
        );
        let (factor, anchor) = factor_and_anchor(b, SelectionHandle::Right, Point2D::new(60., 71.));
        assert_eq!((factor, anchor.x, anchor.y), (1.5, 0., 0.5));
        let (_, anchor) = factor_and_anchor(b, SelectionHandle::TopLeft, Point2D::new(-60., 0.));
        assert_eq!((anchor.x, anchor.y), (1., 1.));
    }
}
