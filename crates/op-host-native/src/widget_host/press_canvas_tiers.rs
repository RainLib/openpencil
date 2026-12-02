//! `apply_press` tier 12 — the canvas itself, plus the Select-tool
//! sub-ladder.
//!
//! Reached only once every overlay, panel, and chrome tier has declined the
//! press. The Select sub-ladder has its own strict order, inherited from
//! the TS `handleSelectMouseDown`: path controls first (so anchor dots near
//! a corner stay grabbable), then arc handles (the sweep handle can overlap
//! the right-mid resize grip), then resize handles, then rotation corners,
//! then frame labels, then ordinary node hits, then the empty-canvas
//! marquee. Every path returns, which is why the sub-ladder yields a plain
//! `bool` rather than an `Option`.

use super::press_ctx::{CanvasPressCtx, PressCtx};
use super::{CreateDragState, DragState, HandleDragState, RotateDragState, WidgetHostNative};
use op_editor_core::host_press_transitions as core_press;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::slides_panel_framing::claim_canvas_press;
use op_editor_ui::widgets::{rotation_corner_at_point, selection_handle_at_point, CanvasViewport};
use op_editor_ui::{Point2D, Rect};

op_editor_ui::impl_prototype_link_host!(WidgetHostNative);

#[cfg(test)]
#[path = "browser_canvas_input_tests.rs"]
mod browser_canvas_input_tests;

#[cfg(test)]
#[path = "prototype_link_input_tests.rs"]
mod prototype_link_input_tests;

#[cfg(test)]
#[path = "canvas_variant_input_tests.rs"]
mod canvas_variant_input_tests;

impl WidgetHostNative {
    /// `None` — the press was not over the canvas at all.
    pub(in crate::widget_host) fn press_canvas_tier(&mut self, ctx: &PressCtx) -> Option<bool> {
        let (x, y) = (ctx.x, ctx.y);
        let viewport_width = ctx.viewport_width;
        let viewport_height = ctx.viewport_height;
        let rename_committed = ctx.rename_committed;
        let text_edit_committed = ctx.text_edit_committed;
        let text_edit_was_active = ctx.text_edit_was_active;
        if !claim_canvas_press(self, x, y, viewport_width, viewport_height) {
            return None;
        }
        op_editor_core::browser_layer::clear_canvas_body_press(&mut self.editor_state);
        if op_preview_core::presentation_handoff::settle_for_canvas_press(
            &mut self.editor_state,
            self.now_ms,
        ) {
            self.mark_dirty();
            return Some(true);
        }
        use op_editor_core::Tool;
        // Any canvas press blurs the chrome text inputs first —
        // node hit or not, the pointer left every input (DOM
        // parity: mousedown anywhere outside an input blurs it).
        let blurred = self.blur_text_inputs_on_blank_press();
        // A press on the canvas while the Git panel is open dismisses
        // it — the panel is a popover (TS parity: clicking off a
        // popover closes it), and a click inside it was already
        // consumed at §0.9, so anything reaching here is genuinely
        // outside. Swallow the press so the dismiss doesn't also
        // select / pan / start drawing.
        if self.editor_state.editor_ui.git_panel.open {
            self.close_git_panel();
            self.mark_dirty();
            return Some(true);
        }
        self.refresh_layout_scene();
        let bundled_comment_mode =
            self.editor_state.is_bundled_library() && self.editor_state.editor_ui.comments.mode;
        if core_press::canvas_pans_on_press(&self.editor_state, self.space_pan)
            && (self.space_pan || !bundled_comment_mode)
        {
            self.drag = Some(DragState {
                last_x: x,
                last_y: y,
            });
            return Some(blurred || rename_committed || text_edit_committed);
        }
        // Comment pins sit above node content, and comment mode owns the
        // press over every drawing tool.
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
        let (cx0, cy0, cw, ch) = self.canvas_region(viewport_width, viewport_height);
        let canvas_rect = Rect {
            origin: Point2D::new(cx0, cy0),
            size: Point2D::new(cw, ch),
        };
        let doc_point = canvas_geometry::canvas_doc_point_unclamped(&self.editor_state, x, y);
        if self
            .editor_state
            .begin_browser_creation(doc_point, self.now_ms)
        {
            self.refresh_layout_scene();
            self.mark_dirty();
            return Some(true);
        }
        if self.editor_state.tool.is_selection() {
            return Some(self.press_canvas_select_tier(&CanvasPressCtx {
                canvas_gradient: ctx.canvas_gradient,
                canvas_prototype: ctx.canvas_prototype,
                x,
                y,
                viewport_width,
                viewport_height,
                canvas_rect,
                doc_point,
                text_edit_was_active,
                blurred,
            }));
        }

        // Pen tool: anchor edit / author (`pen_press.rs`).
        if matches!(self.editor_state.tool, Tool::Pen) {
            return Some(self.apply_pen_tool_press(x, y, viewport_width, viewport_height));
        }

        // Shape / Frame / Text tool: spawn a new node + drag.
        let pre_create = self.editor_state.snapshot_for_history();
        if let Some(node_id) = self.create_node_for_active_tool(doc_point) {
            self.editor_state.history_push_past(pre_create);
            if self.editor_state.tool == Tool::Note {
                self.editor_state.tool = Tool::Select;
                self.editor_state.start_canvas_note_edit(&node_id);
                self.editor_state.ui.text_edit_input.touch(self.now_ms);
                self.editor_state.ui.text_edit_last_ms = self.now_ms.max(1);
                self.mark_dirty();
                return Some(true);
            }
            self.editor_state.set_single_selection(node_id);
            self.create_drag = Some(CreateDragState {
                start_doc_x: doc_point.x,
                start_doc_y: doc_point.y,
            });
            self.mark_dirty();
            return Some(true);
        }

        // Tool didn't accept this point — fall back to pan.
        self.drag = Some(DragState {
            last_x: x,
            last_y: y,
        });
        Some(blurred || rename_committed || text_edit_committed)
    }

    /// Select-tool canvas press. Always consumes, so it returns the
    /// repaint signal directly.
    fn press_canvas_select_tier(&mut self, ctx: &CanvasPressCtx) -> bool {
        let (x, y) = (ctx.x, ctx.y);
        let viewport_width = ctx.viewport_width;
        let viewport_height = ctx.viewport_height;
        let canvas_rect = ctx.canvas_rect;
        let doc_point = ctx.doc_point;
        let text_edit_was_active = ctx.text_edit_was_active;
        let blurred = ctx.blurred;
        if op_editor_ui::widgets::svg_path_point_controls::press(
            self,
            Point2D::new(x, y),
            (viewport_width, viewport_height),
        ) {
            return true;
        }
        if let Some(editing) = self.editor_state.editor_ui.image_crop_editing.clone() {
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
                    viewport_width,
                    viewport_height,
                );
            }
            self.exit_image_crop_edit();
        }
        // Path controls hit-test FIRST (TS handleSelectMouseDown,
        // skia-interaction.ts:277-306) — before arc / resize /
        // rotation, so anchor dots near a corner stay grabbable.
        if self.try_path_anchor_press(x, y, viewport_width, viewport_height) {
            return true;
        }
        let point = Point2D::new(x, y);
        let view = (viewport_width, viewport_height);
        if ctx.canvas_gradient && self.press_canvas_gradient((point, point), view, true) {
            return true;
        }
        if ctx.canvas_prototype
            && !(text_edit_was_active || blurred)
            && self.press_prototype_link(point, view)
        {
            return true;
        }
        // The selected anchor's resolved scene node — shared
        // by the handle-drag + rotation-drag branches below.
        let selected_anchor = self.editor_state.selection.anchor.as_str().to_string();
        // Arc handles take priority over the 8 resize handles —
        // the sweep handle can overlap the right-mid resize grip.
        if let Some((node_id, handle)) = self.arc_handle_hit(x, y, viewport_width, viewport_height)
        {
            if !self.collab_allows_document_mutation(
                op_editor_core::CollabDocumentMutation::Unsupported(
                    op_editor_core::CollabUnsupportedFeature::UnsupportedNodeProperty,
                ),
            ) {
                return true;
            }
            let pre = self.editor_state.snapshot_for_history();
            self.arc_handle_drag = Some(super::ArcHandleDragState {
                node_id: op_editor_core::NodeId::new(&node_id),
                handle,
                start_doc: doc_point,
                moved: false,
                pre_drag_snapshot: pre,
            });
            return true;
        }
        if !text_edit_was_active && self.start_move_selection(canvas_rect, x, y, false) {
            return true;
        }
        if self.editor_state.tool == op_editor_core::Tool::Scale {
            if self.start_scale_gesture(canvas_rect, x, y) {
                return true;
            }
        } else if let Some(handle) = self
            .move_layout_is_stable()
            .then(|| {
                selection_handle_at_point(
                    canvas_rect,
                    &self.layout_scene,
                    &self.editor_state,
                    point,
                )
            })
            .flatten()
        {
            if !self.collab_allows_document_mutation(
                op_editor_core::CollabDocumentMutation::NodePropertyBatch,
            ) {
                return true;
            }
            let (start_authored_x, start_authored_y) = self
                .editor_state
                .selected_node()
                .map(|node| (node.base().x, node.base().y))
                .unwrap_or((None, None));
            if let Some(node) = self
                .layout_scene
                .active_page()
                .and_then(|p| p.find(&selected_anchor))
            {
                // Only handle-drag on nodes with real bounds.
                let raw = node.bounds;
                if raw.size.x > 0.0 || raw.size.y > 0.0 {
                    self.canvas_snap = op_editor_ui::widgets::canvas_snapping::CanvasSnap::capture(
                        &self.editor_state,
                        &self.layout_scene,
                    );
                    self.editor_state.commit_history();
                    self.handle_drag = Some(HandleDragState {
                        handle,
                        start_screen_x: x,
                        start_screen_y: y,
                        start_bounds: raw,
                        start_authored_x,
                        start_authored_y,
                    });
                    return true;
                }
            }
        }
        if self.move_layout_is_stable()
            && rotation_corner_at_point(canvas_rect, &self.layout_scene, &self.editor_state, point)
                .is_some()
        {
            if !self.collab_allows_document_mutation(
                op_editor_core::CollabDocumentMutation::NodeProperty(
                    op_editor_core::CollabNodeField::Rotation,
                ),
            ) {
                return true;
            }
            self.rotate_drag = RotateDragState::capture(
                &self.editor_state,
                &self.layout_scene,
                canvas_rect,
                point,
            );
            if self.rotate_drag.is_some() {
                self.editor_state.editor_ui.last_canvas_click = None;
                return true;
            }
        }
        let canvas = CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
        if let Some(node_id) = canvas.frame_label_at_point(canvas_rect, Point2D::new(x, y)) {
            let ec_id = op_editor_core::NodeId::new(&node_id);
            return self.apply_canvas_node_press(
                vec![ec_id],
                x,
                y,
                text_edit_was_active,
                viewport_width,
                viewport_height,
            );
        }
        if ctx.canvas_gradient && self.press_canvas_gradient((point, point), view, false) {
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
                point,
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
        if let Some(hit_path) = self
            .layout_scene
            .node_path_at_doc_point(doc_point, self.editor_state.viewport.zoom)
        {
            // Relative-level selection / one-step drill / drag start —
            // see `canvas_select_drag.rs`.
            let browser_hit = if plain {
                browser_canvas::prepare_body_press(
                    &mut self.editor_state,
                    &self.layout_scene,
                    viewport_width,
                    viewport_height,
                    point,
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
            let changed = self.apply_canvas_node_press(
                hit_path,
                x,
                y,
                text_edit_was_active,
                viewport_width,
                viewport_height,
            );
            if let Some(id) = browser_hit {
                op_editor_core::browser_layer::arm_canvas_body_press(
                    &mut self.editor_state,
                    &id,
                    point,
                    self.now_ms,
                );
            }
            return changed;
        }
        if !text_edit_was_active && self.start_move_selection(canvas_rect, x, y, true) {
            return true;
        }
        if op_editor_ui::widgets::primary_gradient::keep_empty_canvas(&mut self.editor_state) {
            self.mark_dirty();
            return true;
        }
        // A touch down on empty canvas stays pending until it either crosses
        // gesture slop (viewport pan) or releases as a tap (clear selection).
        // Node hits above retain their ordinary selection / node-drag path.
        if self.editor_state.editor_ui.touch_chrome() {
            // Break node double-tap continuity on down even though selection
            // clearing waits for release. A blank pan must never let the next
            // node tap drill using a stale prior click.
            self.editor_state.editor_ui.last_canvas_click = None;
            self.begin_canvas_touch_gesture(x, y, viewport_width, viewport_height);
            return blurred;
        }

        // Desktop empty-canvas press — start a marquee.
        self.editor_state.editor_ui.last_canvas_click = None;
        let cleared_now = core_press::clear_selection_on_empty_canvas_press(
            &mut self.editor_state,
            self.shift_held,
        );
        if cleared_now {
            self.mark_dirty();
        }
        self.marquee_drag = Some(super::MarqueeDragState {
            start_screen_x: x,
            start_screen_y: y,
            current_screen_x: x,
            current_screen_y: y,
            additive: self.shift_held,
            direct: false,
        });
        cleared_now || blurred
    }
}
