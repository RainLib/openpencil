//! Shared Play-shell glue. Hosts provide their live session, pointer and
//! fullscreen/exit boundaries. None of the shell controls mutate a document.

use crate::{presentation_handoff, PreviewSession};
use op_editor_core::{
    deck_camera_handoff::DeckCameraHandoff,
    preview_slideshow::{slideshow_key, SlideshowKey, SlideshowToolbarButton as Button},
    EditorState, Viewport,
};
use op_editor_ui::{widgets::PresentationShell, Point2D, Rect, RenderBackend, Theme};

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

    fn slideshow_stage_camera(&self, w: f32, h: f32) -> Option<(Viewport, Rect)> {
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

    fn slideshow_camera(&self, w: f32, h: f32) -> Option<(Viewport, Rect)> {
        let target = self.slideshow_stage_camera(w, h)?;
        let ui = &self.play_state().editor_ui;
        let now = self.play_now_ms();
        if let Some(track) = ui
            .preview
            .deck_handoff
            .filter(|t| !t.is_returning() && !t.is_finished(now) && !ui.reduced_motion)
        {
            let current = self.play_state().preview_slideshow()?.current_board()?;
            let board = self.play_session()?.root_scene_rect(current)?;
            let camera = track.current(target.0, now);
            Some((camera, presentation_handoff::project_board(camera, board)))
        } else {
            Some(target)
        }
    }

    fn start_deck_entry(
        &mut self,
        entry: presentation_handoff::DeckEntry,
        canvas_size: (f32, f32),
    ) {
        let launch = self.play_session().and_then(|session| {
            presentation_handoff::deck_launch(self.play_state(), session, canvas_size, &entry)
        });
        let now = self.play_now_ms();
        let ui = &mut self.play_state_mut().editor_ui;
        if let (Some(launch), Some(slides)) = (launch, ui.preview.slideshow.as_mut()) {
            slides.start_from_editor(launch.index, launch.unselected);
        }
        ui.preview.deck_handoff =
            (!ui.reduced_motion).then(|| DeckCameraHandoff::enter(entry.from, now));
    }

    fn start_deck_from_rail(&mut self, active: Option<usize>) {
        let Some(index) = active else {
            return;
        };
        let state = self.play_state_mut();
        if let Some(slides) = state.editor_ui.preview.slideshow.as_mut() {
            let selected = &state.selection;
            let follow = selected.set.len() == 1
                && slides
                    .boards()
                    .iter()
                    .any(|board| board == selected.anchor.as_str());
            slides.start_from_rail(index, follow);
        }
    }

    fn deck_exit(&self, w: f32, h: f32) -> Option<presentation_handoff::DeckExit> {
        self.play_session()?;
        let slides = self.play_state().preview_slideshow()?;
        Some(presentation_handoff::DeckExit {
            from: self.slideshow_camera(w, h).map(|frame| frame.0),
            editor_board: slides
                .editor_return()
                .map(|(board, reframe)| (board.to_string(), reframe)),
        })
    }

    fn settle_deck_entry_for_paint(&mut self, w: f32, h: f32) {
        if self.play_state().editor_ui.preview.deck_handoff.is_none() {
            return;
        }
        let target = self.slideshow_stage_camera(w, h).map(|frame| frame.0);
        let now = self.play_now_ms();
        let ui = &mut self.play_state_mut().editor_ui;
        let Some(mut track) = ui.preview.deck_handoff else {
            return;
        };
        if let Some(target) = target.filter(|_| !ui.reduced_motion && !track.is_finished(now)) {
            track.retarget(target, now);
            ui.preview.deck_handoff = Some(track);
        } else {
            ui.preview.deck_handoff = None;
        }
    }

    fn settle_deck_entry_for_navigation(&mut self) {
        // An explicit slide/zoom command owns the next pose. Do not drive
        // the handoff and the independent Fit/100% track at the same time.
        self.play_state_mut().editor_ui.preview.deck_handoff = None;
    }

    /// Clamped stage gestures hold the endpoint. Only a successful step
    /// takes over the current camera and requests a paint for the new board.
    fn step_play_slideshow(&mut self, delta: i32) -> bool {
        if self.play_session().is_none() || !self.play_state_mut().step_preview_slideshow(delta) {
            return false;
        }
        self.settle_deck_entry_for_navigation();
        self.mark_play_dirty();
        true
    }

    fn paint_deck_scene(
        &self,
        backend: &mut dyn RenderBackend,
        shell: PresentationShell,
        theme: &Theme,
        dark: bool,
    ) {
        let Some((camera, board)) = self.slideshow_camera(shell.stage.size.x, shell.stage.size.y)
        else {
            return;
        };
        let now = self.play_now_ms();
        let context = self
            .play_state()
            .editor_ui
            .preview
            .deck_handoff
            .map_or(0.0, |track| track.context_opacity(now));
        backend.save();
        if context <= 0.0 {
            backend.clip_rect(board);
        }
        self.paint_editor_play_stage(backend, shell.stage, camera);
        backend.restore();
        if context > 0.0 {
            shell.paint_context_mask(backend, theme, dark, board, 1.0 - context);
        }
    }

    fn paint_editor_play_stage(
        &self,
        backend: &mut dyn RenderBackend,
        stage: Rect,
        camera: Viewport,
    ) {
        if let Some(session) = self.play_session() {
            session.paint_scene_for_output(
                backend,
                stage,
                (camera.pan_x, camera.pan_y),
                camera.zoom,
                self.play_now_ms(),
                true,
            );
        }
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
                if self.play_state_mut().cycle_preview_slideshow(-1) {
                    self.settle_deck_entry_for_navigation();
                }
            }
            Button::Next => {
                if self.play_state_mut().cycle_preview_slideshow(1) {
                    self.settle_deck_entry_for_navigation();
                }
            }
            Button::Zoom => {
                self.settle_deck_entry_for_navigation();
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
                    if self.play_state_mut().cycle_preview_slideshow(delta) {
                        self.settle_deck_entry_for_navigation();
                    }
                }
                Some(SlideshowKey::End(last)) => {
                    if self.play_state_mut().preview_slideshow_to_end(last) {
                        self.settle_deck_entry_for_navigation();
                    }
                }
                Some(SlideshowKey::ActualSize(actual)) => {
                    self.settle_deck_entry_for_navigation();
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
