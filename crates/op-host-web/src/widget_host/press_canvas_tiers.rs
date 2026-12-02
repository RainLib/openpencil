//! Web `apply_press` tier 12 — the canvas, plus the Select-tool
//! sub-ladder.
//!
//! Reached only once every overlay, panel, and chrome tier has declined
//! the press. Every path inside the Select sub-ladder returns, which is
//! why it yields a plain `bool` rather than an `Option`.

use super::press_ctx::{CanvasPressCtx, PressCtx};
use super::{DragState, MarqueeDragState, WidgetHost};
use op_editor_core::host_press_transitions as core_press;
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::slides_panel_framing::claim_canvas_press;
use op_editor_ui::widgets::CanvasViewport;
use op_editor_ui::{Point2D, Rect};

op_editor_ui::impl_prototype_link_host!(WidgetHost);

impl WidgetHost {
    #[cfg(test)]
    pub fn apply_cursor_move(&mut self, x: f32, y: f32) -> bool {
        self.apply_cursor_move_with_drag_point(x, y, None, None)
    }

    pub(crate) fn apply_cursor_move_with_drag_point(
        &mut self,
        x: f32,
        y: f32,
        node_drag_point: Option<(f32, f32)>,
        gradient_hover: Option<(f32, f32)>,
    ) -> bool {
        let point = Point2D::new(x, y);
        let browser_changed =
            op_editor_core::browser_layer::set_canvas_pointer(&mut self.editor_state, point);
        if browser_changed {
            self.mark_dirty();
        }
        self.hover_locate_library(point).unwrap_or_else(|| {
            self.with_canvas_gradient_hover(|host| {
                host.route_cursor_move(x, y, node_drag_point, gradient_hover)
            })
        }) || browser_changed
    }

    /// `None` — the press was not over the canvas at all.
    pub(in crate::widget_host) fn press_canvas_tier(&mut self, ctx: &PressCtx) -> Option<bool> {
        let (x, y) = (ctx.x, ctx.y);
        let viewport_width = ctx.viewport_width;
        let viewport_height = ctx.viewport_height;
        let property_focus_committed = ctx.property_focus_committed;
        let rename_committed = ctx.rename_committed;
        let text_edit_committed = ctx.text_edit_committed;
        let text_edit_was_active = ctx.text_edit_was_active;
        if !claim_canvas_press(self, x, y, viewport_width, viewport_height) {
            return None;
        }
        op_editor_core::browser_layer::clear_canvas_body_press(&mut self.editor_state);
        #[cfg(feature = "canvaskit")]
        if op_preview_core::presentation_handoff::settle_for_canvas_press(
            &mut self.editor_state,
            self.now_ms,
        ) {
            self.mark_dirty();
            return Some(true);
        }
        if core_press::canvas_pans_on_press(&self.editor_state, self.space_pan) {
            self.drag = Some(DragState {
                last_x: x,
                last_y: y,
            });
            return Some(rename_committed || text_edit_committed || property_focus_committed);
        }
        // Comment pins sit above node content, and comment mode owns the
        // press over every drawing tool (native parity).
        if self.press_comment_canvas(x, y, viewport_width, viewport_height) {
            return Some(true);
        }
        let point = Point2D::new(x, y);
        let view = (viewport_width, viewport_height);
        if self.move_layout_is_stable()
            && (op_editor_ui::widgets::canvas_note_controls::press(self, point, view)
                || op_editor_ui::widgets::canvas_variant_controls::press(self, point, view)
                || self.press_ascii_effect_badge(point, view))
        {
            return Some(true);
        }
        if self.editor_state.tool.is_selection() {
            return Some(self.press_canvas_select_tier(&CanvasPressCtx {
                canvas_gradient: ctx.canvas_gradient,
                canvas_prototype: ctx.canvas_prototype,
                gradient_point: ctx.gradient_point,
                x,
                y,
                viewport_width,
                viewport_height,
                rename_committed,
                text_edit_was_active,
                text_edit_committed,
                property_focus_committed,
            }));
        }
        let doc_point = canvas_geometry::canvas_doc_point_unclamped(&self.editor_state, x, y);
        if self
            .editor_state
            .begin_browser_creation(doc_point, self.now_ms)
        {
            self.blur_text_inputs_on_blank_press();
            self.mark_editor_state_dirty();
            return Some(true);
        }
        if self.start_create_drag_at(doc_point) {
            return Some(true);
        }

        // Tool didn't accept this point — fall back to pan.
        self.drag = Some(DragState {
            last_x: x,
            last_y: y,
        });
        Some(rename_committed || text_edit_committed || property_focus_committed)
    }

    /// Select-tool canvas press. Always consumes, so it returns the
    /// repaint signal directly.
    fn press_canvas_select_tier(&mut self, ctx: &CanvasPressCtx) -> bool {
        let (x, y) = (ctx.x, ctx.y);
        let viewport_width = ctx.viewport_width;
        let viewport_height = ctx.viewport_height;
        let rename_committed = ctx.rename_committed;
        let text_edit_was_active = ctx.text_edit_was_active;
        let text_edit_committed = ctx.text_edit_committed;
        let property_focus_committed = ctx.property_focus_committed;
        if op_editor_ui::widgets::svg_path_point_controls::press(
            self,
            Point2D::new(x, y),
            (viewport_width, viewport_height),
        ) {
            return true;
        }
        if let Some(editing) = self.editor_state.editor_ui.image_crop_editing.clone() {
            let doc_point = canvas_geometry::canvas_doc_point_unclamped(&self.editor_state, x, y);
            if let Some(hit_path) = self
                .layout_scene
                .node_path_at_doc_point(doc_point, self.editor_state.viewport.zoom)
                .filter(|path| path.iter().any(|id| id == editing.as_str()))
            {
                let hit_path = hit_path
                    .into_iter()
                    .map(op_editor_core::NodeId::new)
                    .collect();
                return self.apply_canvas_node_press(
                    hit_path,
                    x,
                    y,
                    text_edit_was_active,
                    viewport_height,
                );
            }
            self.exit_image_crop_edit();
        }
        if self.try_path_anchor_press(x, y, viewport_width, viewport_height) {
            return true;
        }
        let points = (ctx.gradient_point, Point2D::new(x, y));
        let view = (viewport_width, viewport_height);
        if ctx.canvas_gradient && self.press_canvas_gradient(points, view, true) {
            return true;
        }
        if ctx.canvas_prototype
            && !(text_edit_was_active || rename_committed || property_focus_committed)
            && self.press_prototype_link(points.0, view)
        {
            return true;
        }
        let (cx0, cy0, cw, ch) = self.canvas_region(viewport_width, viewport_height);
        let canvas_rect = Rect::xywh(cx0, cy0, cw, ch);
        if !text_edit_was_active && self.start_move_selection(canvas_rect, x, y, false) {
            return true;
        }
        if self.move_layout_is_stable()
            && (self.try_selection_handle_press(x, y, viewport_width, viewport_height)
                || self.try_rotation_press(canvas_rect, points.1))
        {
            return true;
        }
        // Convert screen → doc to ask which node (if any)
        // is under the cursor — `node_at_doc_point` queries
        // the layout-resolved render scene.
        let doc_point = canvas_geometry::canvas_doc_point_unclamped(&self.editor_state, x, y);
        let canvas = CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
        if let Some(sc_node_id) = canvas.frame_label_at_point(canvas_rect, Point2D::new(x, y)) {
            let node_id = op_editor_core::NodeId::new(&sc_node_id);
            return self.apply_canvas_node_press(
                vec![node_id],
                x,
                y,
                text_edit_was_active,
                viewport_height,
            );
        }
        if ctx.canvas_gradient && self.press_canvas_gradient(points, view, false) {
            return true;
        }
        let plain = !self.shift_held
            && !self.alt_held
            && !self.editor_state.editor_ui.canvas_direct_select_held
            && !text_edit_was_active;
        use op_editor_ui::widgets::browser_canvas;
        if plain
            && browser_canvas::press_entry(
                &mut self.editor_state,
                &self.layout_scene,
                viewport_width,
                viewport_height,
                points.1,
                self.now_ms,
            )
        {
            self.mark_dirty();
            return true;
        }
        if let Some(marquee) = op_editor_ui::widgets::marquee_flow::arm_direct_marquee(
            &mut self.editor_state,
            x,
            y,
            self.shift_held,
        ) {
            self.marquee_drag = Some(marquee);
            self.mark_dirty();
            return true;
        }
        let hit_path = self
            .layout_scene
            .node_path_at_doc_point(doc_point, self.editor_state.viewport.zoom);
        if let Some(hit_path) = hit_path {
            let browser_hit = if plain {
                browser_canvas::prepare_body_press(
                    &mut self.editor_state,
                    &self.layout_scene,
                    viewport_width,
                    viewport_height,
                    points.1,
                    &hit_path,
                )
            } else {
                None
            };
            let hit_path = match &browser_hit {
                Some(id) => vec![id.clone()],
                None => hit_path
                    .into_iter()
                    .map(op_editor_core::NodeId::new)
                    .collect(),
            };
            let changed =
                self.apply_canvas_node_press(hit_path, x, y, text_edit_was_active, viewport_height);
            if let Some(id) = browser_hit {
                op_editor_core::browser_layer::arm_canvas_body_press(
                    &mut self.editor_state,
                    &id,
                    points.1,
                    self.now_ms,
                );
            }
            return changed;
        }
        // Empty within an operable group has a pending tap/translation.
        if !text_edit_was_active && self.start_move_selection(canvas_rect, x, y, true) {
            return true;
        }
        if op_editor_ui::widgets::primary_gradient::keep_empty_canvas(&mut self.editor_state) {
            self.mark_dirty();
            return true;
        }
        // Other empty canvas with Select → marquee.
        self.editor_state.editor_ui.last_canvas_click = None;
        // Shared with native: clear the selection and step out of
        // the entered container (clearing-exits rule). The web copy
        // used to `take()` the container outright — after
        // `clear_selection` the shared `sync_entered_container_
        // with_selection` resolves to the same exit, so the two
        // spellings are behaviour-identical.
        let cleared_now = core_press::clear_selection_on_empty_canvas_press(
            &mut self.editor_state,
            self.shift_held,
        );
        if cleared_now {
            self.mark_dirty();
        }
        self.marquee_drag = Some(MarqueeDragState {
            start_screen_x: x,
            start_screen_y: y,
            current_screen_x: x,
            current_screen_y: y,
            additive: self.shift_held,
            direct: false,
        });
        cleared_now || rename_committed || text_edit_committed || property_focus_committed
    }
}
