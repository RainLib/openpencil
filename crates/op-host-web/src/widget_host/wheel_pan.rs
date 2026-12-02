//! Wheel / trackpad-pan routing on the web `WidgetHost`, plus the
//! transcript scroll hand-off they share.
//!
//! Split out of the `widget_host.rs` spine to keep it under the repo's
//! 800-line cap.

use super::*;
use crate::event::pointer::{classify_wheel_intent, normalize_wheel_delta, WheelIntent};
use op_editor_ui::widgets::{
    editor_navigation_host::NavigationHost, editor_workspace, motion_timeline_flow,
};
use op_editor_ui::Modifiers;
#[cfg(feature = "canvaskit")]
use op_preview_core::presentation_host::PresentationHost;

/// Scale browser pixel scroll on the professional canvas. The cap is
/// radial so one large diagonal packet keeps its intended direction.
fn professional_wheel_pan(delta: Point2D) -> Point2D {
    let gain = 1.5_f32.min(120.0 / delta.x.hypot(delta.y));
    delta * gain
}

#[derive(Clone, Copy)]
struct ProfessionalPixelWheel {
    delta: Point2D,
    modifiers: Modifiers,
}

impl WidgetHost {
    /// Keep the established owner route until the packet reaches the canvas.
    /// Panels see their old, unaccelerated input even when the camera
    /// preference would choose a different action.
    pub(crate) fn apply_browser_wheel(
        &mut self,
        point: Point2D,
        delta: Point2D,
        (width, height): (f32, f32),
        delta_mode: u32,
        modifiers: Modifiers,
    ) -> bool {
        if self.locate_library_owns_input()
            || self.scroll_prototype_link(
                point,
                normalize_wheel_delta(delta.y, delta_mode, height),
                (width, height),
            )
        {
            return true;
        }
        let professional = (delta_mode == 0
            && editor_workspace::active(&self.editor_state)
            && self.editor_state.editor_ui.embed == op_editor_core::EmbedHost::None)
            .then(|| ProfessionalPixelWheel {
                delta: Point2D::new(
                    normalize_wheel_delta(delta.x, 0, width),
                    normalize_wheel_delta(delta.y, 0, height),
                ),
                modifiers,
            });
        match classify_wheel_intent(delta.x, delta.y, delta_mode, width, height, modifiers) {
            WheelIntent::Zoom {
                scroll_delta_y,
                canvas_delta_y,
            } => {
                // LongPage's own plain wheel still scrolls its composition.
                let modified =
                    modifiers.intersects(Modifiers::CTRL | Modifiers::CMD | Modifiers::ALT);
                (!self.is_preview_active()
                    && self.apply_workspace_long_page_wheel(
                        point.x,
                        point.y,
                        scroll_delta_y,
                        modified,
                        width,
                        height,
                    ))
                    || self.apply_wheel_route(
                        point,
                        scroll_delta_y,
                        canvas_delta_y,
                        (width, height),
                        professional,
                    )
            }
            WheelIntent::Pan { dx, dy } => self.apply_pan(
                point,
                Point2D::new(dx, dy),
                (width, height),
                delta_mode == 0,
                professional,
            ),
        }
    }

    /// Only called once the professional canvas itself owns the packet.
    fn apply_professional_pixel_wheel(
        &mut self,
        point: Point2D,
        (width, height): (f32, f32),
        wheel: ProfessionalPixelWheel,
    ) -> bool {
        let zoom = self.editor_state.editor_ui.agent_settings.scroll_wheel_zoom
            || wheel.modifiers.intersects(Modifiers::CTRL | Modifiers::CMD);
        if zoom {
            let cap = if wheel.modifiers.contains(Modifiers::CMD) {
                15.0
            } else {
                30.0
            };
            if wheel.delta.y == 0.0 {
                return false;
            }
            let (cx, cy, _, _) = self.canvas_region(width, height);
            let cursor = point - Point2D::new(cx, cy);
            let before = self.editor_state.viewport;
            let scale = before.zoom * (1.0 - 0.012 * wheel.delta.y.clamp(-cap, cap));
            let range = self.editor_state.canvas_zoom_range();
            self.editor_state.viewport.zoom_to_at(cursor, scale, range);
            if self.editor_state.viewport == before {
                return false;
            }
        } else {
            if wheel.delta.x == 0.0 && wheel.delta.y == 0.0 {
                return false;
            }
            let delta = professional_wheel_pan(wheel.delta * -1.0);
            self.editor_state.viewport.pan(delta.x, delta.y);
        }
        self.editor_state.editor_ui.slide_camera = None;
        // Camera only. The caller repaints without invalidating the layout.
        true
    }

    /// Scroll the chat transcript message list when a wheel / trackpad
    /// pan lands over the panel body — pinned-to-bottom auto-follow
    /// resumes once the user scrolls back to the bottom. Mirrors the
    /// native host's `try_scroll_chat_transcript`.
    fn try_scroll_chat_transcript(
        &mut self,
        x: f32,
        y: f32,
        delta: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let point = Point2D::new(x, y);
        let Some(chat_rect) = self.ai_chat_rect(viewport_width, viewport_height) else {
            return false;
        };
        if let Some(changed) = op_editor_ui::widgets::scroll_flow::scroll_chat_history(
            &mut self.editor_state,
            chat_rect,
            point,
            delta,
        ) {
            if changed {
                self.mark_dirty();
            }
            return true;
        }
        if self.editor_state.chat.messages.is_empty() {
            return false;
        }
        let (body, max) = {
            // `transcript_scroll_max` resolves the cache; owner-stamp so a rebuild
            // here tags the slot with this host's panel rather than UNOWNED.
            let panel = op_editor_ui::widgets::AIChatPlaceholder::from_editor_at(
                &self.editor_state,
                self.now_ms,
            )
            .owned_by(self.chat_panel_owner);
            (
                panel.body_rect(chat_rect),
                panel.transcript_scroll_max(chat_rect),
            )
        };
        if !(body).contains(point) {
            return false;
        }
        let chat = &mut self.editor_state.chat;
        if max <= 0.0 {
            if !chat.transcript_pinned || chat.transcript_scroll.offset != 0.0 {
                chat.transcript_pinned = true;
                chat.transcript_scroll.offset = 0.0;
                self.mark_dirty();
            }
            return true;
        }
        let cur = if chat.transcript_pinned {
            max
        } else {
            chat.transcript_scroll.offset.clamp(0.0, max)
        };
        let next = (cur - delta).clamp(0.0, max);
        let pinned = next >= max - 0.5;
        if (next - chat.transcript_scroll.offset).abs() > f32::EPSILON
            || chat.transcript_pinned != pinned
        {
            chat.transcript_scroll.offset = next;
            chat.transcript_pinned = pinned;
            self.mark_dirty();
        }
        true
    }

    /// Scroll the chat panel's draft input when the wheel lands over a
    /// prompt too long for the box. Runs ahead of the transcript handler
    /// (which bails on an empty message list) so a long first prompt is
    /// scrollable before any turn has been sent.
    fn try_scroll_chat_input(
        &mut self,
        x: f32,
        y: f32,
        delta: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let chat_rect = self.ai_chat_rect(viewport_width, viewport_height);
        let Some(dirty) = op_editor_ui::widgets::scroll_flow::scroll_chat_input(
            &mut self.editor_state,
            chat_rect,
            self.now_ms,
            Point2D::new(x, y),
            delta,
        ) else {
            return false;
        };
        if dirty {
            self.mark_dirty();
        }
        true
    }

    /// Route a vertical scroll delta inside Agent Settings. The open model
    /// and provider menus own the gesture before the settings body, matching
    /// their visual stacking order. Returning `true` for any point inside the
    /// modal also prevents a horizontal-only trackpad gesture from panning the
    /// canvas through the opaque settings surface.
    pub(in crate::widget_host) fn try_scroll_agent_settings(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !self.editor_state.editor_ui.agent_settings_open {
            return false;
        }
        use op_editor_ui::widgets::agent_settings_panel::AgentSettingsPanel;
        let point = Point2D::new(x, y);
        let (model_max, preset_max, body_max) = {
            let panel = AgentSettingsPanel::for_web_editor(&self.editor_state);
            let panel_rect = panel.rect(viewport_width, viewport_height);
            if !panel_rect.contains(point) {
                return false;
            }
            (
                panel.builtin_model_scroll_max_at(panel_rect, point),
                panel.builtin_preset_scroll_max_at(panel_rect, point),
                panel.max_scroll(panel_rect),
            )
        };

        let settings = &mut self.editor_state.editor_ui.agent_settings;
        if let Some(max) = model_max {
            settings
                .builtin_model_menu_scroll
                .scroll_by(-delta_y, max, 0.0);
        } else if let Some(max) = preset_max {
            settings
                .builtin_preset_menu_scroll
                .scroll_by(-delta_y, max, 0.0);
        } else {
            settings.scroll_y.scroll_by(-delta_y, body_max, 0.0);
        }
        // Content moved under a stationary cursor. Re-derive the hover state
        // for both dropdown rows and settings controls so no stale wash stays
        // behind after wheel or trackpad scrolling.
        self.update_agent_settings_hover(x, y);
        self.mark_dirty();
        true
    }

    /// Wheel zoom centered on the cursor when over the canvas.
    #[cfg(test)]
    pub fn apply_wheel(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.apply_wheel_with_canvas_delta(x, y, delta_y, delta_y, viewport_width, viewport_height)
    }

    /// Direct fixture for the pre-existing wheel/zoom route.
    #[cfg(test)]
    pub(crate) fn apply_wheel_with_canvas_delta(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        canvas_delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.apply_wheel_route(
            Point2D::new(x, y),
            delta_y,
            canvas_delta_y,
            (viewport_width, viewport_height),
            None,
        )
    }

    /// The legacy route keeps panel-scroll and canvas-zoom distances
    /// separate. Professional pixel packets override only the camera action.
    fn apply_wheel_route(
        &mut self,
        point: Point2D,
        delta_y: f32,
        canvas_delta_y: f32,
        (viewport_width, viewport_height): (f32, f32),
        professional: Option<ProfessionalPixelWheel>,
    ) -> bool {
        let (x, y) = (point.x, point.y);
        #[cfg(feature = "canvaskit")]
        if self.is_preview_active() {
            if self.device_mode_active() {
                self.apply_device_scroll(delta_y);
            } else if !self.preview_slideshow_active() {
                let mut camera = self.preview_canvas_camera();
                camera.zoom_at(Point2D::new(x, y), canvas_delta_y);
                self.editor_state.editor_ui.preview.canvas_camera = Some(camera);
            }
            return true;
        }
        self.last_viewport_w = viewport_width;
        if let Some(changed) = self.scroll_editor_navigation(
            Point2D::new(x, y),
            delta_y,
            viewport_width,
            viewport_height,
        ) {
            return changed;
        }
        // Studio Home is a takeover: its overlays and page own every wheel.
        if let Some(scrolled) = self.wheel_home(x, y, delta_y, viewport_width, viewport_height) {
            return scrolled;
        }
        self.last_viewport_h = viewport_height;
        if self.try_scroll_missing_fonts_picker(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_html_import_diagnostics(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_settings_font_picker(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_agent_settings(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_design_md_panel(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_icon_picker(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.primary_gradient_wheel(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_scene_template_center(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_prompt_center(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_chat_input(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_chat_transcript(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        // Floating VariablesPanel owns the wheel over its rect.
        if self.try_scroll_variables_panel(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_locale_picker(x, y, delta_y, viewport_width) {
            return true;
        }
        // Side rails scroll their panels instead of zooming the
        // canvas (`widget_host/scroll.rs`).
        if op_editor_ui::widgets::comment_sidebar::host_scroll(
            self,
            Point2D::new(x, y),
            -delta_y,
            (viewport_width, viewport_height),
        ) {
            return true;
        }
        if self.try_scroll_property_panel(x, y, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_layer_panel(x, y, 0.0, delta_y, viewport_width, viewport_height) {
            return true;
        }
        if motion_timeline_flow::scroll(
            &mut self.editor_state,
            Point2D::new(x, y),
            Point2D::new(0.0, delta_y),
            (viewport_width, viewport_height),
        ) {
            return true;
        }
        if !self.over_canvas(x, y, viewport_width, viewport_height) {
            return false;
        }
        if let Some(wheel) = professional {
            return self.apply_professional_pixel_wheel(
                point,
                (viewport_width, viewport_height),
                wheel,
            );
        }
        // Cursor is in canvas-local coords — subtract the live
        // canvas-region offset (sidebar collapse aware).
        let (cx0, cy0, _cw, _ch) = self.canvas_region(viewport_width, viewport_height);
        let cursor = Point2D::new(x - cx0, y - cy0);
        self.editor_state.editor_ui.slide_camera = None;
        let range = self.editor_state.canvas_zoom_range();
        self.editor_state
            .viewport
            .zoom_at_in_range(cursor, canvas_delta_y, range);
        // A wheel zoom only changes the viewport (camera); the document-space
        // layout scene is unchanged, so keep the layout cache intact — no
        // `mark_dirty()` (matches native `scroll.rs`). The wheel listener
        // repaints off this `true` return.
        true
    }

    /// Direct trackpad pan and non-pixel browser wheels use their existing
    /// logical deltas. Only pixel wheel events use the canvas response below.
    #[allow(dead_code)]
    pub fn apply_pan_gesture(
        &mut self,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.apply_pan(
            Point2D::new(x, y),
            Point2D::new(dx, dy),
            (viewport_width, viewport_height),
            false,
            None,
        )
    }

    #[cfg(test)]
    pub(crate) fn wheel_pan(
        &mut self,
        (x, y): (f32, f32),
        (dx, dy): (f32, f32),
        viewport: (f32, f32),
        delta_mode: u32,
    ) -> bool {
        self.apply_pan(
            Point2D::new(x, y),
            Point2D::new(dx, dy),
            viewport,
            delta_mode == 0,
            None,
        )
    }

    fn apply_pan(
        &mut self,
        point: Point2D,
        delta: Point2D,
        (viewport_width, viewport_height): (f32, f32),
        browser_pixels: bool,
        professional: Option<ProfessionalPixelWheel>,
    ) -> bool {
        let (x, y, dx, dy) = (point.x, point.y, delta.x, delta.y);
        #[cfg(feature = "canvaskit")]
        if self.is_preview_active() {
            if self.device_mode_active() {
                self.apply_device_scroll(dy);
            } else if !self.preview_slideshow_active() {
                let mut camera = self.preview_canvas_camera();
                camera.pan(dx, dy);
                self.editor_state.editor_ui.preview.canvas_camera = Some(camera);
            }
            return true;
        }
        if let Some(changed) =
            self.scroll_rail_menu(Point2D::new(x, y), dy, (viewport_width, viewport_height))
        {
            return changed;
        }
        if let Some(changed) =
            self.scroll_composer_model_picker(point, dy, viewport_width, viewport_height)
        {
            return changed;
        }
        if let Some(scrolled) = self.wheel_home(x, y, dy, viewport_width, viewport_height) {
            return scrolled;
        }
        if self.try_scroll_missing_fonts_picker(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_html_import_diagnostics(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        self.last_viewport_w = viewport_width;
        self.last_viewport_h = viewport_height;
        if self.try_scroll_settings_font_picker(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_agent_settings(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_variables_panel(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_locale_picker(x, y, dy, viewport_width) {
            return true;
        }
        if self.try_scroll_design_md_panel(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_icon_picker(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if dx.abs() > dy.abs() {
            if let Some(rect) = self.scene_template_panel_rect(viewport_width, viewport_height) {
                if let Some(changed) =
                    op_editor_ui::widgets::scene_template_panel::scroll_featured_row(
                        &mut self.editor_state,
                        rect,
                        op_editor_ui::Point2D::new(x, y),
                        dx,
                    )
                {
                    if changed {
                        self.mark_dirty();
                    }
                    return true;
                }
            }
        }
        if self.try_scroll_scene_template_center(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_prompt_center(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_chat_input(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_chat_transcript(x, y, dy, viewport_width, viewport_height) {
            return true;
        }
        if op_editor_ui::widgets::comment_sidebar::host_scroll(
            self,
            Point2D::new(x, y),
            -dy,
            (viewport_width, viewport_height),
        ) {
            return true;
        }
        if self.try_scroll_property_panel_2d(x, y, dx, dy, viewport_width, viewport_height) {
            return true;
        }
        if self.try_scroll_layer_panel(x, y, dx, dy, viewport_width, viewport_height) {
            return true;
        }
        if motion_timeline_flow::scroll(
            &mut self.editor_state,
            Point2D::new(x, y),
            Point2D::new(dx, dy),
            (viewport_width, viewport_height),
        ) {
            return true;
        }
        if !self.over_canvas(x, y, viewport_width, viewport_height) {
            return false;
        }
        if let Some(wheel) = professional {
            return self.apply_professional_pixel_wheel(
                point,
                (viewport_width, viewport_height),
                wheel,
            );
        }
        if dx == 0.0 && dy == 0.0 {
            return false;
        }
        // Panels and Preview consume the original delta above. Apply the
        // professional canvas response only after all their hit tests.
        let delta = if browser_pixels && editor_workspace::active(&self.editor_state) {
            professional_wheel_pan(delta)
        } else {
            delta
        };
        self.editor_state.editor_ui.slide_camera = None;
        self.editor_state.viewport.pan(delta.x, delta.y);
        // Trackpad pan only translates the viewport; keep the layout cache
        // intact — no `mark_dirty()` (matches the canvas pan-drag + native).
        true
    }

    pub fn apply_pan_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if self.locate_library_owns_input() || self.prototype_link_captured() {
            return false;
        }
        #[cfg(feature = "canvaskit")]
        if self.is_preview_active() {
            return false;
        }
        self.last_viewport_w = viewport_width;
        self.last_viewport_h = viewport_height;
        let ui = &self.editor_state.editor_ui;
        if ui
            .home
            .dashboard
            .motion(self.now_ms, ui.reduced_motion)
            .is_some()
        {
            return false;
        }
        if self.over_topmost_panel(x, y, viewport_width, viewport_height)
            || !self.over_canvas(x, y, viewport_width, viewport_height)
        {
            return false;
        }
        self.editor_state.editor_ui.slide_camera = None;
        self.drag = Some(DragState {
            last_x: x,
            last_y: y,
        });
        true
    }
}
