//! Shared Play-shell glue. Hosts provide their live session, pointer and
//! fullscreen/exit boundaries. None of the shell controls mutate a document.

use crate::PreviewSession;
use op_editor_core::{
    preview_slideshow::{slideshow_key, SlideshowKey, SlideshowToolbarButton as Button},
    EditorState, Viewport,
};
use op_editor_ui::{widgets::PresentationShell, Point2D, Rect};

/// Adapter shared by native Skia and CanvasKit presentation surfaces.
pub trait PresentationHost {
    fn play_state(&self) -> &EditorState;
    fn play_session(&self) -> Option<&PreviewSession>;
    fn play_state_mut(&mut self) -> &mut EditorState;
    fn play_session_mut(&mut self) -> Option<&mut PreviewSession>;
    fn play_cursor_mut(&mut self) -> &mut Option<(f32, f32)>;
    fn run_play_window_control(&mut self, button: Button);
    fn mark_play_dirty(&mut self);
    fn play_now_ms(&self) -> u64;

    fn presentation_shell(&self, w: f32, h: f32) -> PresentationShell {
        let deck = self.play_session().is_some() && self.play_state().preview_slideshow().is_some();
        PresentationShell::new(w, h, deck, self.play_state().editor_ui.touch_chrome())
    }

    fn slideshow_camera(&self, w: f32, h: f32) -> Option<(Viewport, Rect)> {
        let state = self.play_state();
        let current = state.preview_slideshow()?.current_board()?;
        let board = self.play_session()?.root_scene_rect(current)?;
        let ui = &state.editor_ui;
        let amount = ui
            .preview
            .slideshow_zoom
            .amount(self.play_now_ms(), ui.reduced_motion);
        self.presentation_shell(w, h).deck_camera_at(board, amount)
    }

    fn set_slideshow_zoom(&mut self, actual_size: bool) {
        let now_ms = self.play_now_ms();
        let ui = &mut self.play_state_mut().editor_ui;
        ui.preview
            .slideshow_zoom
            .set_target(actual_size, now_ms, ui.reduced_motion);
    }

    fn settle_slideshow_zoom_for_paint(&mut self) {
        let now_ms = self.play_now_ms();
        let ui = &mut self.play_state_mut().editor_ui;
        ui.preview
            .slideshow_zoom
            .settle_for_paint(now_ms, ui.reduced_motion);
    }

    fn slideshow_zoom_deadline_ms(&self) -> Option<u64> {
        self.play_session()?;
        let state = self.play_state();
        state.preview_slideshow()?;
        state
            .editor_ui
            .preview
            .slideshow_zoom
            .next_deadline_ms(self.play_now_ms())
    }

    fn preview_canvas_camera(&self) -> Viewport {
        let state = self.play_state();
        state
            .editor_ui
            .preview
            .canvas_camera
            .unwrap_or(state.viewport)
    }

    /// The painted control owns the press even when disabled. Seed hover
    /// for touch streams that send a Down and Up with no Move.
    fn slideshow_toolbar_press(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let hit = self.presentation_shell(w, h).hit_test(Point2D::new(x, y));
        let preview = &mut self.play_state_mut().editor_ui.preview;
        let cleared_focus = preview.toolbar_focus.take().is_some();
        if hit.is_some() {
            preview.toolbar_pressed = hit;
            preview.toolbar_hover = hit;
            *self.play_cursor_mut() = Some((x, y));
        }
        if hit.is_some() || cleared_focus {
            self.mark_play_dirty();
        }
        hit.is_some()
    }

    fn slideshow_toolbar_hover(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        *self.play_cursor_mut() = Some((x, y));
        let hit = self.presentation_shell(w, h).hit_test(Point2D::new(x, y));
        let preview = &mut self.play_state_mut().editor_ui.preview;
        if preview.toolbar_hover == hit {
            return false;
        }
        preview.toolbar_hover = hit;
        self.mark_play_dirty();
        true
    }

    /// Release is consumed even when the pointer was dragged off a control.
    fn slideshow_toolbar_release(&mut self) -> bool {
        let preview = &mut self.play_state_mut().editor_ui.preview;
        let Some(pressed) = preview.toolbar_pressed.take() else {
            return false;
        };
        if preview.toolbar_hover == Some(pressed) {
            self.activate_play_control(pressed);
        }
        self.mark_play_dirty();
        true
    }

    fn activate_play_control(&mut self, button: Button) {
        match button {
            Button::Previous => {
                self.play_state_mut().cycle_preview_slideshow(-1);
            }
            Button::Next => {
                self.play_state_mut().cycle_preview_slideshow(1);
            }
            Button::Zoom => {
                let actual_size = self
                    .play_state()
                    .editor_ui
                    .preview
                    .slideshow_zoom
                    .actual_size();
                self.set_slideshow_zoom(!actual_size);
            }
            Button::Replay => {
                let now_ms = self.play_now_ms();
                if let Some(session) = self.play_session_mut() {
                    session.replay_motion(now_ms);
                }
            }
            Button::Exit | Button::Fullscreen => self.run_play_window_control(button),
        }
        self.mark_play_dirty();
    }

    /// Deck commands are transient. App keys are forwarded to the original
    /// widget runtime, using its existing transition and input policy.
    fn dispatch_play_key(&mut self, key: &str, shift: bool) -> bool {
        use jian_core::gesture::pointer::Modifiers;
        if self.play_session().is_some() && self.play_state().preview_slideshow().is_some() {
            match slideshow_key(key) {
                Some(SlideshowKey::Step(delta)) => {
                    self.play_state_mut().cycle_preview_slideshow(delta);
                }
                Some(SlideshowKey::End(last)) => {
                    self.play_state_mut().preview_slideshow_to_end(last);
                }
                Some(SlideshowKey::ActualSize(actual)) => {
                    self.set_slideshow_zoom(actual);
                }
                None => return false,
            }
            self.mark_play_dirty();
            return true;
        }
        let mods = if shift {
            Modifiers::SHIFT
        } else {
            Modifiers::empty()
        };
        let Some(session) = self.play_session_mut() else {
            return false;
        };
        let handled = session.dispatch_key(key, mods);
        // Focus/caret state can change without a semantic event.
        self.mark_play_dirty();
        handled
    }
}
