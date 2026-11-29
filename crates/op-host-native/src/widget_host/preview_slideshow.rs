//! Play surface for decks and interactive previews. The hosts share stage geometry;
//! the original PreviewSession owns scene painting, input and authored animation.

use super::input::NODE_DRAG_THRESHOLD_PX;
use super::*;
use crate::backend::NativeFrameBackend;
use op_editor_core::preview_slideshow::SlideshowToolbarButton as Button;
use op_editor_ui::RenderBackend;
use op_preview_core::presentation_host::PresentationHost;
use op_preview_core::PlayCanvasSceneTarget;

#[cfg(all(test, target_os = "macos", feature = "gl-host"))]
#[path = "preview_pen_canvas_tests.rs"]
mod pen_canvas_tests;
#[cfg(all(test, target_os = "macos", feature = "gl-host"))]
#[path = "preview_pen_routed_fade_tests.rs"]
mod pen_routed_fade_tests;

/// Minimum screen-space travel before a presentation drag becomes a swipe.
///
/// This deliberately leaves a wide neutral band above the ordinary 4px tap
/// slop: a slightly wandering finger must cancel the tap without accidentally
/// changing slides. Logical host pixels are points on the mobile players, so
/// 48px is also a comfortable touch threshold there.
const SLIDESHOW_SWIPE_THRESHOLD_PX: f32 = 48.0;

/// Horizontal motion must beat vertical motion by this factor before a deck
/// changes slides. Near-diagonal and vertical drags stay inert, which lets a
/// presenter reposition their finger without an unexpected page change.
const SLIDESHOW_SWIPE_AXIS_DOMINANCE: f32 = 1.25;

impl PresentationHost for WidgetHostNative {
    fn play_state(&self) -> &op_editor_core::EditorState {
        &self.editor_state
    }

    fn play_session(&self) -> Option<&op_preview_core::PreviewSession> {
        self.preview.as_ref()
    }

    fn play_state_mut(&mut self) -> &mut op_editor_core::EditorState {
        &mut self.editor_state
    }

    fn play_session_mut(&mut self) -> Option<&mut op_preview_core::PreviewSession> {
        self.preview.as_mut()
    }

    fn play_cursor_mut(&mut self) -> &mut Option<(f32, f32)> {
        &mut self.slideshow_cursor
    }

    fn play_now_ms(&self) -> u64 {
        self.now_ms
    }

    fn mark_play_dirty(&mut self) {
        self.mark_dirty();
    }

    fn run_play_window_control(&mut self, button: Button) {
        match button {
            Button::Exit => self.exit_preview(),
            Button::Fullscreen => {
                let ui = &mut self.editor_state.editor_ui;
                ui.preview.owns_fullscreen = !ui.window_fullscreen;
                ui.pending_fullscreen_toggle = true;
            }
            _ => {}
        }
    }
}

impl PlayCanvasSceneTarget for NativeFrameBackend<'_> {
    fn backend_mut(&mut self) -> &mut dyn RenderBackend {
        self
    }

    fn paint_scene_content(&mut self, zoom: f32, paint: &mut dyn FnMut(&mut dyn RenderBackend)) {
        self.with_editor_scene_painters(zoom, |frame| paint(frame));
    }

    #[cfg(target_os = "macos")]
    fn paint_fade_scene_content(
        &mut self,
        zoom: f32,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) {
        // Each route layer enters independently with its own shader clock
        // and stage clip. Compatible color captures rebind in the renderer.
        self.with_editor_scene_painters(zoom, |frame| paint(frame));
    }
}

impl WidgetHostNative {
    /// Whether preview is currently presenting a deck.
    ///
    /// Both halves matter: the editor state carries the deck, the host
    /// carries the live session that paints it. A slideshow without a
    /// session would paint nothing and swallow the arrow keys.
    pub fn preview_slideshow_active(&self) -> bool {
        self.preview.is_some() && self.editor_state.preview_slideshow().is_some()
    }

    /// Start presenting board 0 if the document entering Play is a deck.
    ///
    /// Called from `enter_preview` once the session exists. A document that
    /// is not a deck leaves preview untouched.
    pub(in crate::widget_host) fn begin_slideshow_if_deck(&mut self) -> bool {
        if !self.editor_state.begin_preview_slideshow() {
            return false;
        }
        // A deck has no phone / desktop dimension to it — it is presented at
        // its own aspect. Canvas is the device mode that adds no chrome, so
        // the switcher (hidden while presenting) still reads truthfully if
        // the user leaves the slideshow.
        //
        // `initialize_device_preview` ran first and inferred Desktop from the
        // board's width, building a device frame with it. That frame has to
        // go, not just be painted around: a left-over frame makes Exit start
        // the device merge animation instead of leaving, so the presentation
        // would refuse to close.
        self.editor_state.editor_ui.preview.device = Some(PreviewDeviceKind::Canvas);
        self.clear_device_preview_state();
        self.preview_mode_transition = None;
        true
    }

    /// Move one board forward or back, holding at the end of the deck.
    pub fn preview_slideshow_step(&mut self, delta: i32) -> bool {
        self.step_play_slideshow(delta)
    }

    pub(in crate::widget_host) fn paint_play_surface(
        &mut self,
        backend: &mut NativeFrameBackend<'_>,
        w: f32,
        h: f32,
    ) {
        self.settle_slideshow_zoom_for_paint();
        self.settle_deck_entry_for_paint(w, h);
        if self.preview.is_none() {
            return;
        }
        let ui = &self.editor_state.editor_ui;
        let shell = self.presentation_shell(w, h);
        shell.paint_stage(
            backend,
            &self.theme,
            ui.theme_mode == op_editor_core::ThemeMode::Dark,
        );
        if self.preview_slideshow_active() {
            self.paint_deck_scene(
                backend,
                shell,
                &self.theme,
                ui.theme_mode == op_editor_core::ThemeMode::Dark,
            );
        } else {
            if self.device_mode_active() {
                self.paint_device_frame(backend, shell.stage);
            } else {
                self.paint_native_play_canvas(backend, shell.stage);
            }
            self.paint_preview_switcher(backend, shell.stage);
            self.paint_screen_switcher(backend, shell.stage);
        }
        let fullscreen = ui.window_fullscreen;
        shell.paint_controls(
            backend,
            &ui.preview,
            &self.theme,
            fullscreen,
            ui.theme_mode == op_editor_core::ThemeMode::Dark,
        );
    }

    fn paint_native_play_canvas(&self, frame: &mut NativeFrameBackend<'_>, stage: Rect) {
        if let Some(session) = self.play_session() {
            session.paint_editor_canvas_scene(
                frame,
                stage,
                self.preview_canvas_camera(),
                self.now_ms,
            );
        }
    }

    /// Jump to the first (`last = false`) or last board — Home / End.
    pub fn preview_slideshow_to_end(&mut self, last: bool) -> bool {
        if !self.preview_slideshow_active() {
            return false;
        }
        if !self.editor_state.preview_slideshow_to_end(last) {
            return false;
        }
        self.mark_dirty();
        true
    }

    /// Remember where a press on the board landed, so the release can tell a
    /// click from a drag.
    ///
    /// Presses on the board belong to the presentation, not to the widget
    /// runtime: a slide is being shown, not filled in, so nothing is
    /// forwarded to the runtime while presenting.
    pub(in crate::widget_host) fn slideshow_board_press(&mut self, x: f32, y: f32) {
        self.slideshow_press_screen = Some((x, y));
        self.slideshow_cursor = Some((x, y));
    }

    /// Preserve the platform's authoritative pointer-up position for a
    /// presentation gesture. Mobile event streams are allowed to deliver a
    /// quick flick or drag-off as Down + Up without an intervening Move;
    /// without this narrow endpoint update a flick still looks like the tap
    /// seeded above and a toolbar drag-off can activate the pressed control.
    ///
    /// Ordinary editor and interactive-preview drags are intentionally
    /// untouched. Their release behavior must not gain a synthesized Move.
    pub fn preview_slideshow_release_point(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if self
            .editor_state
            .editor_ui
            .preview
            .toolbar_pressed
            .is_some()
        {
            self.slideshow_toolbar_hover(x, y, viewport_w, viewport_h);
            return true;
        }
        if self.slideshow_press_screen.is_none() {
            return false;
        }
        self.slideshow_cursor = Some((x, y));
        true
    }

    /// Resolve a board gesture on release. A tap advances, a deliberate left
    /// or right swipe changes slides in that direction, and every other drag
    /// is inert. Returns whether a board press was in flight.
    ///
    /// The deck clamps at the last board: a click there does nothing rather
    /// than wrapping or exiting. An accidental exit costs the presenter their
    /// place in front of an audience; a dead click costs nothing.
    pub(in crate::widget_host) fn slideshow_board_release(&mut self) -> bool {
        let Some((press_x, press_y)) = self.slideshow_press_screen.take() else {
            return false;
        };
        let (last_x, last_y) = self.slideshow_cursor.unwrap_or((press_x, press_y));
        let delta_x = last_x - press_x;
        let delta_y = last_y - press_y;
        let horizontal = delta_x.abs();
        let vertical = delta_y.abs();
        let travel = horizontal.max(vertical);
        if travel <= NODE_DRAG_THRESHOLD_PX {
            self.preview_slideshow_step(1);
        } else if horizontal >= SLIDESHOW_SWIPE_THRESHOLD_PX
            && horizontal >= vertical * SLIDESHOW_SWIPE_AXIS_DOMINANCE
        {
            // Content follows the finger: dragging it left reveals the next
            // slide, while dragging it right returns to the previous one.
            self.preview_slideshow_step(if delta_x < 0.0 { 1 } else { -1 });
        }
        self.mark_dirty();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_points_only_update_an_armed_board_gesture() {
        let mut host = WidgetHostNative::new();

        assert!(!host.preview_slideshow_release_point(90.0, 40.0, 390.0, 844.0));
        assert_eq!(host.slideshow_cursor, None);

        host.slideshow_board_press(20.0, 30.0);
        assert!(host.preview_slideshow_release_point(90.0, 40.0, 390.0, 844.0));
        assert_eq!(host.slideshow_cursor, Some((90.0, 40.0)));
    }
}

#[cfg(all(test, not(target_os = "windows")))]
#[path = "preview_slideshow_swipe_tests.rs"]
mod swipe_tests;

#[cfg(all(test, not(target_os = "windows")))]
#[path = "preview_slideshow_touch_tests.rs"]
mod touch_tests;

#[cfg(all(test, not(target_os = "windows")))]
#[path = "presentation_regression_tests.rs"]
mod regression_tests;
