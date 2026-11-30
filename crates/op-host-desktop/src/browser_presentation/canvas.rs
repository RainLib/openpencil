//! Inline Browser lifecycle. The laid-out design stays editable around the
//! clipped WebKit view. Moving a guest between surfaces never rebuilds it.

use op_editor_core::browser_layer::{self, BrowserSource};
use op_editor_ui::{widgets::browser_canvas, Rect};
use winit::{
    event::{ElementState, WindowEvent},
    keyboard::{Key, NamedKey},
};

use super::{macos::Placement, take_matching_entry, BrowserPresentationError as Error, DesktopApp};

impl DesktopApp {
    fn inline_bounds(&mut self) -> Option<Rect> {
        let state = self.host.editor_state();
        if !browser_layer::can_preview_inline(state)
            || browser_canvas::covered(state)
            || self.browser_presentation.sidebar.covers_canvas()
        {
            return None;
        }
        let id = browser_layer::selected_slot(state)?.base.id.clone();
        Some(self.host.layout_scene().active_page()?.find(&id)?.bounds)
    }

    fn inline_placement(&self, bounds: Rect) -> Option<browser_canvas::Placement> {
        browser_canvas::placement(
            self.host.editor_state(),
            bounds,
            self.viewport_width,
            self.viewport_height,
        )
    }

    pub(super) fn sync_inline_browser(&mut self, source: Option<BrowserSource>) {
        if let Some((_, browser)) = self.browser_presentation.inline.as_ref() {
            let state = self.host.editor_state();
            let keep = !self.browser_presentation.active()
                && browser_layer::can_preview_inline(state)
                && !browser_canvas::covered(state)
                && !self.browser_presentation.sidebar.covers_canvas()
                && !browser.native.modal_is_open()
                && browser.binding.as_ref().is_some_and(|binding| {
                    self.browser_layer_binding(&binding.source).as_ref() == Some(binding)
                })
                && self.browser_navigation_policy() == browser.policy;
            if keep {
                return;
            }
            self.exit_inline_browser(None);
        }
        if let Some(source) = source.filter(|_| !self.browser_presentation.active()) {
            if let Err(error) = self.preview_browser_inline(source) {
                tracing::warn!(%error, "could not open the inline Browser");
                let now = self.host.now_ms();
                self.host.editor_state_mut().editor_ui.show_toast(
                    error.to_string(),
                    Vec::new(),
                    op_editor_core::editor_toast::EditorToastLevel::Warn,
                    now,
                );
                self.request_redraw(true);
            }
        }
    }

    fn preview_browser_inline(&mut self, source: BrowserSource) -> Result<(), Error> {
        let bounds = self.inline_bounds().ok_or(Error::CanvasUnavailable)?;
        let (w, h) = (self.viewport_width, self.viewport_height);
        let state = self.host.editor_state_mut();
        let pose = state.viewport;
        let slide_camera = state.editor_ui.slide_camera.clone();
        browser_canvas::fit(state, bounds, w, h);
        let result = self.mount_inline_browser(source, bounds);
        if result.is_err() {
            let state = self.host.editor_state_mut();
            state.viewport = pose;
            state.editor_ui.slide_camera = slide_camera;
        }
        result
    }

    fn mount_inline_browser(&mut self, source: BrowserSource, bounds: Rect) -> Result<(), Error> {
        let placement = self
            .inline_placement(bounds)
            .ok_or(Error::CanvasUnavailable)?;
        let binding = self
            .browser_layer_binding(&source)
            .ok_or(Error::IneligibleSelection)?;
        let policy = self.browser_navigation_policy();
        let source_sidebar = self
            .browser_presentation
            .sidebar
            .session
            .as_ref()
            .is_some_and(|(_, session)| {
                session.binding.as_ref() == Some(&binding) && session.policy == policy
            });
        let (id, mut browser) = self.acquire_browser(Some(binding), policy)?;
        browser
            .native
            .set_document_path(self.current_path.as_deref());
        if let Err(error) = browser.native.mount(Placement::Canvas(placement), false) {
            if source_sidebar {
                self.browser_presentation.sidebar.session = Some((id, browser));
            } else {
                self.browser_presentation.park(id, browser, true);
            }
            return Err(error);
        }
        if source_sidebar {
            self.close_sidebar();
        }
        browser.native.focus(false);
        self.browser_presentation.inline = Some((id, browser));
        self.pending_cursor_move = None;
        self.sync_native_ime();
        self.request_redraw(true);
        Ok(())
    }

    pub(super) fn layout_inline_browser(&mut self) {
        if self.browser_presentation.inline.is_none() {
            return;
        }
        let placement = self
            .inline_bounds()
            .and_then(|bounds| self.inline_placement(bounds));
        if let Some(placement) = placement {
            if let Some((_, browser)) = self.browser_presentation.inline.as_ref() {
                browser.native.layout(Placement::Canvas(placement));
            }
        } else {
            self.exit_inline_browser(None);
        }
    }

    pub(super) fn exit_inline_browser(&mut self, expected: Option<u64>) {
        if let Some((id, browser)) =
            take_matching_entry(&mut self.browser_presentation.inline, expected)
        {
            self.browser_presentation.park(id, browser, true);
            self.refresh_design_cursor();
            self.sync_native_ime();
            self.request_redraw(true);
        }
    }

    pub(super) fn browser_inline_filters(&mut self, event: &WindowEvent) -> bool {
        let Some((_, browser)) = self.browser_presentation.inline.as_ref() else {
            return false;
        };
        match event {
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && event.logical_key == Key::Named(NamedKey::Escape)
                {
                    self.exit_inline_browser(None);
                    return true;
                }
                browser.native.owns_focus()
            }
            WindowEvent::Ime(_) => browser.native.owns_focus(),
            WindowEvent::CursorMoved { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::PinchGesture { .. }
            | WindowEvent::DroppedFile(_)
            | WindowEvent::HoveredFile(_) => browser.native.contains_pointer(),
            _ => false,
        }
    }
}
