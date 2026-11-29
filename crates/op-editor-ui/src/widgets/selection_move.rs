//! Professional-canvas Move union geometry and detached pointer drafts.

use super::host_canvas_geometry as canvas_geometry;
use super::SelectionHandle;
use crate::layout_scene::LayoutScene;
use crate::{Point2D, Rect};
use op_editor_core::selection_move::{
    self, MoveOperation, MoveSelection, MoveSelectionEdit, MovingEdge,
};
use op_editor_core::{DocRect, EditorState, NodeId, Viewport};
use op_pen_loader::SceneBuildCache;

const TAP_SLOP: f32 = 4.0;
const TRANSLATE_SLOP: f32 = 5.0;
// The DPR-2 reference uses resize cursors through ±7 CSS px, but not
// at ±8. Corners own this square; side strips use the same half-width.
const HANDLE_SLOP: f32 = 7.0;

#[derive(Clone, Copy)]
enum MovePress {
    Handle(SelectionHandle),
    Blank,
}

pub struct MoveGesture {
    source: MoveSelection,
    start: Point2D,
    last: Point2D,
    viewport: Viewport,
    press: MovePress,
    shift_on_press: bool,
    tap_possible: bool,
    dragged: bool,
    draft: Option<MoveSelectionEdit>,
}

fn root_bounds(scene: &LayoutScene, id: &NodeId) -> Option<DocRect> {
    let node = scene
        .active_page()?
        .children
        .iter()
        .find(|node| node.id == id.as_str() && !node.hidden)?;
    let r = node.aggregate_bounds();
    Some(DocRect {
        x: r.origin.x.into(),
        y: r.origin.y.into(),
        w: r.size.x.into(),
        h: r.size.y.into(),
    })
}

pub(super) fn resolved_union(state: &EditorState, scene: &LayoutScene) -> Option<DocRect> {
    selection_move::resolved_bounds(state, |id| root_bounds(scene, id))
}

pub(super) fn project(bounds: DocRect, canvas: Rect, viewport: &Viewport) -> Rect {
    let origin = canvas.origin
        + Point2D::new(viewport.pan_x, viewport.pan_y)
        + Point2D::new(bounds.x as f32, bounds.y as f32) * viewport.zoom;
    Rect {
        origin,
        size: Point2D::new(bounds.w as f32, bounds.h as f32) * viewport.zoom,
    }
}

fn handle_at(rect: Rect, p: Point2D) -> Option<SelectionHandle> {
    use SelectionHandle::*;
    let x0 = rect.origin.x;
    let y0 = rect.origin.y;
    let x1 = x0 + rect.size.x;
    let y1 = y0 + rect.size.y;
    // Corner affordances own the overlap. Edges are hittable along their
    // span, but they don't own a visible midpoint grip.
    let corners = [
        (TopLeft, Point2D::new(x0, y0)),
        (TopRight, Point2D::new(x1, y0)),
        (BottomRight, Point2D::new(x1, y1)),
        (BottomLeft, Point2D::new(x0, y1)),
    ];
    if let Some((h, _)) = corners
        .into_iter()
        .filter(|(_, c)| (p - *c).abs().max_element() <= HANDLE_SLOP)
        .min_by(|(_, a), (_, b)| p.distance_squared(*a).total_cmp(&p.distance_squared(*b)))
    {
        return Some(h);
    }
    let left = (p.x - x0).abs();
    let right = (p.x - x1).abs();
    let top = (p.y - y0).abs();
    let bottom = (p.y - y1).abs();
    if (x0..=x1).contains(&p.x) && top.min(bottom) <= HANDLE_SLOP {
        Some(if top <= bottom { Top } else { Bottom })
    } else if (y0..=y1).contains(&p.y) && left.min(right) <= HANDLE_SLOP {
        Some(if left <= right { Left } else { Right })
    } else {
        None
    }
}

fn operation(press: MovePress) -> MoveOperation {
    match press {
        MovePress::Blank => MoveOperation::Translate,
        MovePress::Handle(h) => {
            let side = |min| {
                if min {
                    MovingEdge::Min
                } else {
                    MovingEdge::Max
                }
            };
            MoveOperation::Resize {
                x: h.resizes_width().then(|| side(h.moves_left_edge())),
                y: h.resizes_height().then(|| side(h.moves_top_edge())),
            }
        }
    }
}

pub fn hover_handle(
    state: &EditorState,
    scene: &LayoutScene,
    p: Point2D,
    view: (f32, f32),
) -> Option<SelectionHandle> {
    let (w, h) = view;
    if state.tool != op_editor_core::Tool::Select
        || state.selection_count() < 2
        || !canvas_geometry::over_canvas(state, p.x, p.y, w, h)
        || state.editor_ui.editor_menus.move_tools_open
        || state.editor_ui.agent_settings_open
        || state.ui.color_picker.is_some()
        || state.editor_ui.comments.popover_hit(p.x, p.y).is_some()
    {
        return None;
    }
    let rect = project(
        resolved_union(state, scene)?,
        canvas_geometry::canvas_rect(state, w, h),
        &state.viewport,
    );
    let handle = handle_at(rect, p)?;
    let pins = super::comment_pins::comment_pins(state, scene, w, h);
    super::comment_pins::pin_at(&pins, p)
        .is_none()
        .then_some(handle)
}

/// A host shows only one detached pointer draft at a time. Selection and
/// the active-page cache itself still belong to the authored editor state.
pub fn canvas_selection_preview(
    state: &EditorState,
    cache: &SceneBuildCache,
    scale: Option<&super::selection_scale::ScaleGesture>,
    movement: Option<&MoveGesture>,
) -> Option<(LayoutScene, SceneBuildCache)> {
    scale
        .and_then(|gesture| gesture.preview(state, cache))
        .or_else(|| movement?.preview(state, cache))
        .or_else(|| {
            let roots = op_editor_core::primary_gradient::endpoint_preview_roots(state)?;
            Some(cache.preview_roots(state, &roots))
        })
}

impl MoveGesture {
    pub fn begin(
        state: &EditorState,
        scene: &LayoutScene,
        canvas: Rect,
        point: Point2D,
        blank: bool,
        shift: bool,
    ) -> Option<Self> {
        let union = project(resolved_union(state, scene)?, canvas, &state.viewport);
        let press = if blank {
            // The host only calls this after the actual node/label hit tier.
            union.contains(point).then_some(MovePress::Blank)?
        } else {
            MovePress::Handle(handle_at(union, point)?)
        };
        let source = MoveSelection::capture(state, |id| root_bounds(scene, id))?;
        Some(Self {
            source,
            start: point,
            last: point,
            viewport: state.viewport,
            press,
            shift_on_press: shift,
            tap_possible: true,
            dragged: false,
            draft: None,
        })
    }

    fn current(&self, state: &EditorState) -> bool {
        self.viewport == state.viewport && self.source.current(state)
    }

    pub fn handle(&self, state: &EditorState) -> Option<SelectionHandle> {
        match self.press {
            MovePress::Handle(h) if self.current(state) => Some(h),
            _ => None,
        }
    }

    pub fn hiding_selection(&self, state: &EditorState) -> bool {
        matches!(self.press, MovePress::Blank) && self.dragged && self.current(state)
    }

    pub fn escape(&mut self, state: &mut EditorState) -> bool {
        self.viewport == state.viewport && self.source.deselect_while_held(state)
    }

    pub fn is_escaped_resize(&self) -> bool {
        matches!(self.press, MovePress::Handle(_)) && self.source.deselected_while_held()
    }

    pub fn update(&mut self, state: &EditorState, point: Point2D, shift: bool) {
        if !self.current(state) {
            self.draft = None;
            return;
        }
        // Only an already-started translation keeps following after Escape.
        // Resize keeps its last draft, including Shift, and a press that
        // never armed an edit cannot start one after the pair is deselected.
        if self.source.deselected_while_held()
            && !matches!(self.press, MovePress::Blank if self.dragged)
        {
            return;
        }
        self.last = point;
        let travelled = point - self.start;
        if !travelled.is_finite() {
            self.draft = None;
            return;
        }
        if matches!(self.press, MovePress::Blank) && !self.dragged {
            let distance = travelled.length_squared();
            self.tap_possible &= distance <= TAP_SLOP * TAP_SLOP;
            self.dragged = distance >= TRANSLATE_SLOP * TRANSLATE_SLOP;
            if !self.dragged {
                return;
            }
        }
        let delta = travelled / self.viewport.zoom.max(0.0001);
        self.draft = self.source.prepare(
            state,
            operation(self.press),
            (delta.x.into(), delta.y.into()),
            shift,
        );
    }

    pub fn update_shift(&mut self, state: &EditorState, shift: bool) {
        if matches!(self.press, MovePress::Handle(_)) {
            self.update(state, self.last, shift);
        }
    }

    pub fn preview(
        &self,
        state: &EditorState,
        scene_cache: &SceneBuildCache,
    ) -> Option<(LayoutScene, SceneBuildCache)> {
        if !self.current(state) {
            return None;
        }
        let roots = self.source.preview_roots(state, self.draft.as_ref()?)?;
        Some(scene_cache.preview_roots(state, &roots))
    }

    pub fn finish(self, state: &mut EditorState) -> bool {
        if !self.current(state) {
            return false;
        }
        if let Some(draft) = self.draft {
            return self.source.commit(state, draft);
        }
        if matches!(self.press, MovePress::Blank)
            && self.tap_possible
            && !self.dragged
            && !self.source.deselected_while_held()
        {
            return op_editor_core::host_press_transitions::clear_selection_on_empty_canvas_press(
                state,
                self.shift_on_press,
            );
        }
        false
    }
}

/// Both hosts retain their input tiers. The shared lifecycle owns capture,
/// preview, cancellation, modifier changes and the single commit on release.
#[macro_export]
macro_rules! impl_selection_move_gesture {
    ($host:ty) => {
        impl $host {
            /// Install the runner's modifier state before pointer dispatch.
            /// A held Move resize reprojects immediately when Shift changes.
            pub fn set_modifier_shift(&mut self, held: bool) {
                if self.shift_held != held {
                    self.shift_held = held;
                    if let Some(gesture) = self.move_selection.as_mut() {
                        gesture.update_shift(&self.editor_state, held);
                        self.mark_dirty();
                    }
                }
            }

            /// Keep temporary pan above a pending Move hit.
            pub fn set_space_pan(&mut self, held: bool) {
                if held {
                    self.cancel_prototype_link();
                    self.cancel_move_selection();
                }
                self.space_pan = held;
            }

            fn move_layout_is_stable(&self) -> bool {
                self.layout_transition
                    .as_ref()
                    .is_none_or(|t| !t.is_active(self.now_ms))
            }

            fn start_move_selection(
                &mut self,
                canvas: $crate::Rect,
                x: f32,
                y: f32,
                blank: bool,
            ) -> bool {
                if self.alt_held || self.space_pan || !self.move_layout_is_stable() {
                    return false;
                }
                let gesture = $crate::widgets::selection_move::MoveGesture::begin(
                    &self.editor_state,
                    &self.layout_scene,
                    canvas,
                    $crate::Point2D::new(x, y),
                    blank,
                    self.shift_held,
                );
                if let Some(gesture) = gesture {
                    self.move_selection = Some(gesture);
                    self.editor_state.editor_ui.last_canvas_click = None;
                    self.editor_state.editor_ui.canvas_hover_node = None;
                    self.mark_dirty();
                    return true;
                }
                false
            }

            pub(crate) fn update_move_selection(&mut self, x: f32, y: f32) -> bool {
                let Some(gesture) = self.move_selection.as_mut() else {
                    return false;
                };
                gesture.update(
                    &self.editor_state,
                    $crate::Point2D::new(x, y),
                    self.shift_held,
                );
                self.mark_dirty();
                true
            }

            fn move_shader_or_component_placement(&mut self, x: f32, y: f32) -> Option<bool> {
                $crate::widgets::property_panel_inner_shadow::move_shader_gesture(
                    self,
                    $crate::Point2D::new(x, y),
                )
                .or_else(|| self.track_component_placement(x, y))
            }

            fn release_selection_edit_gesture(&mut self) -> bool {
                $crate::widgets::property_panel_inner_shadow::finish_shader_gesture(self)
                    || self.release_primary_gradient()
                    || self.release_move_selection()
                    || self.release_scale_gesture()
            }

            fn release_move_selection(&mut self) -> bool {
                let Some(gesture) = self.move_selection.take() else {
                    return false;
                };
                gesture.finish(&mut self.editor_state);
                self.mark_dirty();
                true
            }

            fn escape_move_selection(&mut self) -> bool {
                let Some(gesture) = self.move_selection.as_mut() else {
                    return false;
                };
                if !gesture.escape(&mut self.editor_state) {
                    return self.cancel_move_selection();
                }
                self.mark_dirty();
                true
            }

            /// The resize cursor still belongs to the held input after Escape.
            /// Pointer runners clear that last cursor on release, without a move.
            pub fn has_escaped_move_resize(&self) -> bool {
                self.move_selection
                    .as_ref()
                    .is_some_and($crate::widgets::selection_move::MoveGesture::is_escaped_resize)
            }

            pub fn cancel_move_selection(&mut self) -> bool {
                if self.move_selection.take().is_none() {
                    return false;
                }
                self.mark_dirty();
                true
            }

            fn move_selection_handle_hint(
                &self,
                x: f32,
                y: f32,
                view: (f32, f32),
            ) -> Option<$crate::widgets::SelectionHandle> {
                if let Some(gesture) = self.move_selection.as_ref() {
                    return gesture.handle(&self.editor_state);
                }
                if self.space_pan || self.alt_held || !self.move_layout_is_stable() {
                    return None;
                }
                $crate::widgets::selection_move::hover_handle(
                    &self.editor_state,
                    &self.layout_scene,
                    $crate::Point2D::new(x, y),
                    view,
                )
            }
        }
    };
}
