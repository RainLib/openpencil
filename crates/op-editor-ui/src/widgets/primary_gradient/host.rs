//! Keep the native and browser adapters identical without changing their
//! unrelated modal, canvas or Inspector dispatch tiers.

use crate::widgets::property_panel_image_assets::ImagePopoverInputGeometry;
use crate::widgets::{PaintCx, PropertyPanel};
use crate::{Rect, RenderBackend};
use op_editor_core::EditorState;

/// Paint the late Inspector overlay pass in the same order on both platforms.
pub fn paint_inspector_overlays(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    panel: &PropertyPanel,
    inspector: Rect,
    viewport: (f32, f32),
) -> Option<ImagePopoverInputGeometry> {
    let mut cx = PaintCx { backend };
    panel.paint_overlays(&mut cx, inspector);
    super::paint(&mut cx, state, panel, inspector, viewport.0, viewport.1);
    crate::widgets::property_panel_inner_shadow::paint(&mut cx, state, panel, inspector, viewport);
    panel.image_popover_input_geometry(inspector, backend)
}

#[macro_export]
macro_rules! impl_primary_gradient_host {
    ($host:ty) => {
        impl $host {
            pub(in crate::widget_host) fn sync_primary_gradient(&mut self) {
                use op_editor_core::primary_gradient as model;
                use $crate::widgets::primary_gradient::{self as gradient, canvas};
                if op_editor_core::inner_shadow::discard_if_stale(&mut self.editor_state) {
                    self.mark_dirty();
                }
                if gradient::sync(&mut self.editor_state) {
                    self.scene_cache.invalidate();
                    self.mark_dirty();
                }
                if model::endpoint_drag_kind(&self.editor_state).is_none() {
                    self.gradient_endpoint_pointer = None;
                } else if !canvas::allows_input(&self.editor_state, self.now_ms)
                    || self.space_pan
                    || !self.move_layout_is_stable()
                {
                    self.gradient_endpoint_pointer = None;
                    model::cancel_endpoint_drag(&mut self.editor_state);
                    self.mark_dirty();
                }
            }

            pub(in crate::widget_host) fn activate_primary_gradient_control(&mut self) -> bool {
                if !$crate::widgets::primary_gradient::activate_focused(&mut self.editor_state) {
                    return false;
                }
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn step_primary_gradient_format(&mut self, dy: f32) -> bool {
                if !$crate::widgets::primary_gradient::step_format(&mut self.editor_state, dy) {
                    return false;
                }
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn primary_gradient_format_has_focus(&self) -> bool {
                $crate::widgets::primary_gradient::owns_format_keyboard(&self.editor_state)
            }

            fn canvas_gradient_tier_allowed(&self) -> bool {
                use $crate::widgets::primary_gradient::canvas;
                !self.alt_held
                    && !self.space_pan
                    && !self.editor_state.editor_ui.canvas_direct_select_held
                    && self.move_layout_is_stable()
                    && canvas::allows_input(&self.editor_state, self.now_ms)
            }

            pub(in crate::widget_host) fn canvas_gradient_press_allowed(&mut self) -> bool {
                let allowed = self.canvas_gradient_tier_allowed();
                self.clear_canvas_gradient_hover();
                allowed
            }

            pub fn clear_canvas_gradient_hover(&mut self) -> bool {
                if $crate::widgets::primary_gradient::canvas::take_hover(&mut self.editor_state)
                    .is_none()
                {
                    return false;
                }
                self.mark_dirty();
                true
            }

            /// Blur can swallow pointer-up. Never leave a canvas preview
            /// waiting for an unrelated later release to commit it.
            pub fn cancel_canvas_gradient_interaction(&mut self) -> bool {
                use op_editor_core::primary_gradient as model;
                let cleared = self.clear_canvas_gradient_hover();
                let captured = self.gradient_endpoint_pointer.take().is_some();
                if !model::cancel_canvas_drag(&mut self.editor_state) && !captured {
                    return cleared;
                }
                self.scene_cache.invalidate();
                self.mark_dirty();
                true
            }

            pub fn update_canvas_gradient_drag(&mut self, x: f32, y: f32) -> Option<bool> {
                use op_editor_core::primary_gradient::{self as model, GradientDragKind};
                (self.gradient_endpoint_drag_captured()
                    || model::drag_kind(&self.editor_state)
                        == Some(GradientDragKind::CanvasPosition))
                .then(|| self.drag_primary_gradient(x, y).unwrap_or(false))
            }

            pub fn gradient_endpoint_drag_captured(&self) -> bool {
                self.gradient_endpoint_pointer.is_some()
            }

            fn owns_gradient_endpoint(
                &self,
                pointer: $crate::widgets::primary_gradient::canvas::EndpointPointer,
            ) -> bool {
                !self.space_pan
                    && self.move_layout_is_stable()
                    && pointer.can_continue(
                        &self.editor_state,
                        &self.layout_scene,
                        (self.last_viewport_w, self.last_viewport_h),
                        self.now_ms,
                    )
            }

            pub(in crate::widget_host) fn gradient_endpoint_cursor(
                &self,
                x: f32,
                y: f32,
                size: (f32, f32),
            ) -> Option<$crate::widgets::primary_gradient::canvas::EndpointCursor> {
                use $crate::widgets::primary_gradient::{self as gradient, canvas};
                if let Some(pointer) = self.gradient_endpoint_pointer {
                    return self
                        .owns_gradient_endpoint(pointer)
                        .then_some(canvas::EndpointCursor::Grabbing);
                }
                if !self.canvas_gradient_tier_allowed() {
                    return None;
                }
                let point = $crate::Point2D::new(x, y);
                if gradient::covers_canvas_point(
                    &self.editor_state,
                    &self.layout_scene,
                    self.property_rect(size.0, size.1),
                    size,
                    point,
                ) {
                    return None;
                }
                canvas::endpoint_cursor(
                    &self.editor_state,
                    &self.layout_scene,
                    size,
                    point,
                    self.now_ms,
                )
            }

            pub(in crate::widget_host) fn press_canvas_gradient(
                &mut self,
                points: ($crate::Point2D, $crate::Point2D),
                size: (f32, f32),
                grips_only: bool,
            ) -> bool {
                use $crate::widgets::primary_gradient::{
                    self as gradient,
                    canvas::{self, EndpointPress},
                };
                // A fractional hit can straddle chrome even though the
                // compatibility press traveled down the canvas ladder.
                if points.0 != points.1
                    && gradient::covers_canvas_point(
                        &self.editor_state,
                        &self.layout_scene,
                        self.property_rect(size.0, size.1),
                        size,
                        points.0,
                    )
                {
                    return false;
                }
                if grips_only {
                    match canvas::press_endpoint(
                        &mut self.editor_state,
                        &self.layout_scene,
                        size,
                        points,
                        self.now_ms,
                        self.shift_held,
                    ) {
                        EndpointPress::Captured(pointer) => {
                            self.gradient_endpoint_pointer = Some(pointer);
                            self.mark_dirty();
                            return true;
                        }
                        EndpointPress::Handled => {
                            self.mark_dirty();
                            return true;
                        }
                        EndpointPress::Pass => (),
                    }
                }
                // Measured Shift lands the white endpoint without enabling
                // any new modified color-stop presses.
                if self.shift_held
                    || !canvas::press_with_anchor(
                        &mut self.editor_state,
                        &self.layout_scene,
                        size,
                        points,
                        self.now_ms,
                        grips_only,
                    )
                {
                    return false;
                }
                self.scene_cache.invalidate();
                self.editor_state_dirty = true;
                true
            }

            pub(in crate::widget_host) fn with_canvas_gradient_hover(
                &mut self,
                route: impl FnOnce(&mut Self) -> bool,
            ) -> bool {
                let old =
                    $crate::widgets::primary_gradient::canvas::take_hover(&mut self.editor_state);
                let changed = route(self);
                let next = self
                    .editor_state
                    .ui
                    .gradient_inspector
                    .as_ref()
                    .and_then(|ui| ui.canvas_hover);
                changed || old != next
            }

            pub(in crate::widget_host) fn hover_canvas_gradient(&mut self, x: f32, y: f32) {
                use $crate::widgets::primary_gradient::{self as gradient, canvas};
                if self.space_pan
                    || self.shift_held
                    || self.alt_held
                    || self.editor_state.editor_ui.canvas_direct_select_held
                    || !self.move_layout_is_stable()
                    || !canvas::allows_input(&self.editor_state, self.now_ms)
                {
                    return;
                }
                let size = (self.last_viewport_w, self.last_viewport_h);
                // The Inspector popup can overlap the canvas. Its existing
                // press ladder wins even when the pointer is over a Path.
                if gradient::covers_canvas_point(
                    &self.editor_state,
                    &self.layout_scene,
                    self.property_rect(size.0, size.1),
                    size,
                    $crate::Point2D::new(x, y),
                ) {
                    return;
                }
                canvas::hover(
                    &mut self.editor_state,
                    &self.layout_scene,
                    size,
                    $crate::Point2D::new(x, y),
                    self.now_ms,
                );
            }

            pub(in crate::widget_host) fn press_primary_gradient(
                &mut self,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            ) -> Option<bool> {
                use $crate::widgets::primary_gradient::{self as gradient, Press};
                self.editor_state.ui.gradient_inspector.as_ref()?;
                let inspector = self.property_rect(w, h);
                match gradient::press(
                    &mut self.editor_state,
                    &self.layout_scene,
                    inspector,
                    w,
                    h,
                    $crate::Point2D::new(x, y),
                    self.now_ms,
                ) {
                    Press::Pass => None,
                    Press::Closed => {
                        self.mark_dirty();
                        None
                    }
                    Press::Handled => {
                        if op_editor_core::primary_gradient::drag_kind(&self.editor_state).is_some()
                        {
                            self.scene_cache.invalidate();
                            self.editor_state_dirty = true;
                        } else {
                            self.mark_dirty();
                        }
                        Some(true)
                    }
                    Press::Action(action) => {
                        self.apply_property_action(action);
                        Some(true)
                    }
                }
            }

            pub(in crate::widget_host) fn drag_primary_gradient(
                &mut self,
                x: f32,
                y: f32,
            ) -> Option<bool> {
                use op_editor_core::primary_gradient::{self as model, GradientDragKind};
                use $crate::widgets::primary_gradient as gradient;
                let point = $crate::Point2D::new(x, y);
                if let Some(pointer) = self.gradient_endpoint_pointer {
                    if !self.owns_gradient_endpoint(pointer) {
                        self.gradient_endpoint_pointer = None;
                        model::cancel_endpoint_drag(&mut self.editor_state);
                        return Some(true);
                    }
                    let changed = pointer.update(&mut self.editor_state, point);
                    if model::endpoint_drag_kind(&self.editor_state).is_none() {
                        self.gradient_endpoint_pointer = None;
                    }
                    // Held geometry only changes the transient scene, never
                    // invalidates the authored scene's revision or cache.
                    return Some(changed);
                }
                let kind = model::drag_kind(&self.editor_state)?;
                let changed = if kind == GradientDragKind::CanvasPosition {
                    gradient::canvas::drag(
                        &mut self.editor_state,
                        &self.layout_scene,
                        point,
                        self.now_ms,
                    )
                } else {
                    let (w, h) = (self.last_viewport_w, self.last_viewport_h);
                    let inspector = self.property_rect(w, h);
                    gradient::drag(
                        &mut self.editor_state,
                        &self.layout_scene,
                        inspector,
                        w,
                        h,
                        point,
                    )?
                };
                if changed {
                    self.scene_cache.invalidate();
                    self.editor_state_dirty = true;
                }
                Some(changed)
            }

            pub(in crate::widget_host) fn release_primary_gradient(&mut self) -> bool {
                if self.finish_gradient_endpoint(false) {
                    return true;
                }
                use op_editor_core::primary_gradient::{self as model, GradientDragKind};
                use $crate::widgets::primary_gradient as gradient;
                let handled = if model::drag_kind(&self.editor_state)
                    == Some(GradientDragKind::CanvasPosition)
                    && !gradient::canvas::can_finish(
                        &self.editor_state,
                        &self.layout_scene,
                        self.now_ms,
                    ) {
                    model::cancel_drag(&mut self.editor_state)
                } else {
                    gradient::release(&mut self.editor_state)
                };
                if !handled {
                    return false;
                }
                self.scene_cache.invalidate();
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn escape_primary_gradient(&mut self) -> bool {
                if self.finish_gradient_endpoint(true) {
                    return true;
                }
                if !$crate::widgets::primary_gradient::escape(&mut self.editor_state) {
                    return false;
                }
                self.scene_cache.invalidate();
                self.mark_dirty();
                true
            }

            fn finish_gradient_endpoint(&mut self, close: bool) -> bool {
                use op_editor_core::primary_gradient as model;
                let Some(pointer) = self.gradient_endpoint_pointer.take() else {
                    return false;
                };
                if self.owns_gradient_endpoint(pointer) {
                    model::finish_endpoint_drag(&mut self.editor_state);
                } else {
                    model::cancel_endpoint_drag(&mut self.editor_state);
                }
                // White Escape saves the last applied point before closing.
                // No active capture survives this path or accepts later motion.
                if close {
                    model::close(&mut self.editor_state);
                }
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn escape_inspector_inputs(&mut self) -> bool {
                use op_editor_core::host_escape_transitions as escape;
                if self.close_numeric_scale_presets(true)
                    || escape::escape_effect_param_focus(&mut self.editor_state)
                {
                    self.mark_dirty();
                    return true;
                }
                if self.escape_primary_gradient() {
                    return true;
                }
                if escape::escape_property_focus(&mut self.editor_state) {
                    self.mark_dirty();
                    return true;
                }
                false
            }

            pub(in crate::widget_host) fn tab_primary_gradient(&mut self, backward: bool) -> bool {
                if self.editor_state.ui.gradient_inspector.is_none() {
                    return false;
                }
                let (w, h) = (self.last_viewport_w, self.last_viewport_h);
                let inspector = self.property_rect(w, h);
                if !$crate::widgets::primary_gradient::tab(
                    &mut self.editor_state,
                    &self.layout_scene,
                    inspector,
                    w,
                    h,
                    backward,
                    self.now_ms,
                ) {
                    return false;
                }
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn primary_gradient_wheel(
                &mut self,
                x: f32,
                y: f32,
                dy: f32,
                w: f32,
                h: f32,
            ) -> bool {
                if $crate::widgets::property_panel_inner_shadow::type_menu_covers(
                    &self.editor_state,
                    (w, h),
                    $crate::Point2D::new(x, y),
                    self.now_ms,
                ) {
                    return true;
                }
                if self.editor_state.ui.gradient_inspector.is_none() {
                    return false;
                }
                let inspector = self.property_rect(w, h);
                if !$crate::widgets::primary_gradient::wheel(
                    &mut self.editor_state,
                    &self.layout_scene,
                    inspector,
                    w,
                    h,
                    $crate::Point2D::new(x, y),
                    dy,
                ) {
                    return false;
                }
                self.mark_dirty();
                true
            }
        }
    };
}
