//! Canvas Scale pointer handling shared by both hosts.

use super::canvas_snapping::CanvasSnap;
use super::SelectionHandle;
use crate::layout_scene::LayoutScene;
use crate::{Point2D, Rect};
use op_editor_core::align_guides::AlignmentGuide;
use op_editor_core::selection_scale::{
    ScaleAnchor, ScaleEdit, ScalePointerTransform, ScaleSelection,
};
use op_editor_core::{DocRect, EditorState, Tool, Viewport};
use op_pen_loader::SceneBuildCache;

#[derive(Debug)]
pub struct ScaleGesture {
    pub handle: SelectionHandle,
    source: ScaleSelection,
    start: Point2D,
    viewport: Viewport,
    snap: Option<CanvasSnap>,
    guides: Vec<AlignmentGuide>,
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
        if !scale_canvas_active(state)
            || !super::canvas_viewport::selection_transform_enabled(state)
        {
            return None;
        }
        let source = capture(state, scene)?;
        let handle = super::canvas_viewport::scale_handle_at_point(canvas, &source, state, start)?;
        Some(Self {
            handle,
            source,
            start,
            viewport: state.viewport,
            snap: CanvasSnap::capture(state, scene),
            guides: Vec::new(),
            factor: 1.0,
            draft: None,
        })
    }

    pub fn update(&mut self, state: &EditorState, point: Point2D, centered: bool) {
        self.guides.clear();
        let delta = (point - self.start) / self.viewport.zoom.max(0.0001);
        if !self.current(state) || !delta.is_finite() || delta == Point2D::ZERO {
            self.draft = None;
            return;
        }
        let (bounds, radians) = self.source.handle_geometry();
        let (sin, cos) = (radians as f32).sin_cos();
        let local = Point2D::new(delta.x * cos + delta.y * sin, delta.y * cos - delta.x * sin);
        let local = super::canvas_snapping::scale_delta(
            state,
            self.snap.as_ref(),
            bounds,
            self.handle,
            (f64::from(local.x), f64::from(local.y)),
            &mut self.guides,
        );
        let transform = pointer_transform(bounds, self.handle, local, centered);
        // The authored document cannot contain a zero-sized transform.
        // Keep the last valid preview on the exact crossing sample.
        if transform.factor != 0.0 {
            self.factor = transform.factor;
            self.draft = self.source.prepare_pointer(state, transform);
        }
    }

    fn current(&self, state: &EditorState) -> bool {
        scale_canvas_active(state) && self.source.current(state) && self.viewport == state.viewport
    }

    pub fn preview_geometry(&self, state: &EditorState) -> Option<(DocRect, f64)> {
        self.current(state)
            .then_some(self.draft.as_ref()?.handle_geometry())
    }

    pub fn guides(&self) -> &[AlignmentGuide] {
        &self.guides
    }

    pub fn preview(
        &self,
        state: &EditorState,
        scene_cache: &SceneBuildCache,
    ) -> Option<(LayoutScene, SceneBuildCache)> {
        if !self.current(state) {
            return None;
        }
        scene_cache.scale_preview(state, self.draft.as_ref()?)
    }

    pub fn preview_factor(&self) -> Option<f64> {
        self.draft.as_ref().map(|_| self.factor)
    }

    pub fn commit(self, state: &mut EditorState) -> bool {
        if !self.current(state) {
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

fn pointer_transform(
    bounds: DocRect,
    handle: SelectionHandle,
    delta: (f64, f64),
    centered: bool,
) -> ScalePointerTransform {
    let x = if handle.moves_left_edge() { -1.0 } else { 1.0 };
    let y = if handle.moves_top_edge() { -1.0 } else { 1.0 };
    let travel = if centered { 2.0 } else { 1.0 };
    let w = handle
        .resizes_width()
        .then(|| 1.0 + x * delta.0 * travel / bounds.w);
    let h = handle
        .resizes_height()
        .then(|| 1.0 + y * delta.1 * travel / bounds.h);
    // Compare magnitudes, then preserve each axis sign independently when
    // a grip crosses its pivot. Ink always uses the unsigned magnitude.
    let factor = match (w, h) {
        (Some(w), Some(h)) => w.abs().max(h.abs()),
        (Some(v), None) | (None, Some(v)) => v.abs(),
        (None, None) => 1.0,
    };
    let opposite = |moves_axis: bool, direction: f64| {
        if moves_axis && !centered {
            (1.0 - direction) / 2.0
        } else {
            0.5
        }
    };
    ScalePointerTransform {
        factor,
        anchor: ScaleAnchor {
            x: opposite(w.is_some(), x),
            y: opposite(h.is_some(), y),
        },
        flip_x: w.is_some_and(|ratio| ratio < 0.0),
        flip_y: h.is_some_and(|ratio| ratio < 0.0),
    }
}

/// Each platform keeps its input tiers, paint and scheduling. These arms
/// single-source the Scale-specific capture, commit and cancel lifecycle.
#[macro_export]
macro_rules! impl_selection_scale_gesture {
    ($host:ty) => {
        $crate::impl_scale_inspector!($host);

        impl $host {
            fn start_scale_gesture(&mut self, canvas: $crate::Rect, x: f32, y: f32) -> bool {
                if !self.move_layout_is_stable() {
                    return false;
                }
                self.scale_gesture = $crate::widgets::selection_scale::ScaleGesture::begin(
                    &self.editor_state,
                    &self.layout_scene,
                    canvas,
                    $crate::Point2D::new(x, y),
                );
                if self.scale_gesture.is_some() {
                    self.editor_state.editor_ui.last_canvas_click = None;
                    self.editor_state.editor_ui.canvas_hover_node = None;
                    self.editor_state.editor_ui.active_guides.clear();
                    self.mark_dirty();
                    return true;
                }
                false
            }

            pub fn update_scale_gesture(&mut self, x: f32, y: f32) -> bool {
                let Some(gesture) = self.scale_gesture.as_mut() else {
                    return false;
                };
                gesture.update(
                    &self.editor_state,
                    $crate::Point2D::new(x, y),
                    self.alt_held,
                );
                self.editor_state.ui.scale_inspector.drag_factor = gesture.preview_factor();
                self.editor_state.editor_ui.active_guides.clear();
                self.editor_state
                    .editor_ui
                    .active_guides
                    .extend_from_slice(gesture.guides());
                self.mark_dirty();
                true
            }

            fn release_scale_gesture(&mut self) -> bool {
                let Some(gesture) = self.scale_gesture.take() else {
                    return false;
                };
                self.editor_state.ui.scale_inspector.drag_factor = None;
                self.editor_state.editor_ui.active_guides.clear();
                gesture.commit(&mut self.editor_state);
                self.mark_dirty();
                true
            }

            pub fn cancel_scale_gesture(&mut self) -> bool {
                if self.scale_gesture.take().is_none() {
                    return false;
                }
                self.editor_state.ui.scale_inspector.drag_factor = None;
                self.editor_state.editor_ui.active_guides.clear();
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
        assert_eq!(pointer_transform(b, corner, (60., 10.), false).factor, 1.5);
        assert_eq!(
            pointer_transform(b, corner, (-60., -10.), false).factor,
            0.875
        );
        let ScalePointerTransform { factor, anchor, .. } =
            pointer_transform(b, SelectionHandle::Right, (60., 71.), false);
        assert_eq!((factor, anchor.x, anchor.y), (1.5, 0., 0.5));
        let anchor = pointer_transform(b, SelectionHandle::TopLeft, (-60., 0.), false).anchor;
        assert_eq!((anchor.x, anchor.y), (1., 1.));
    }

    #[test]
    fn scale_center_and_crossing_use_signed_ratios_without_negative_ink() {
        let b = DocRect {
            x: 50.0,
            y: 30.0,
            w: 120.0,
            h: 80.0,
        };
        let option = pointer_transform(b, SelectionHandle::BottomRight, (30., 5.), true);
        assert_eq!(
            (option.factor, option.anchor.x, option.anchor.y),
            (1.5, 0.5, 0.5)
        );
        let crossed = pointer_transform(b, SelectionHandle::BottomRight, (-300., 10.), false);
        assert_eq!(crossed.factor, 1.5);
        assert!(crossed.flip_x);
        assert!(!crossed.flip_y);
    }
}
