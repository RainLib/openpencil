//! One bound WebKit guest moves between passive canvas, live canvas, Sidebar
//! and Present. Exiting interaction does not unmount or navigate the guest.

use op_editor_core::browser_layer::{self, BrowserSource, InlineActivation};
use op_editor_ui::{widgets::browser_canvas, Rect};
use winit::{
    event::{ElementState, WindowEvent},
    keyboard::{Key, NamedKey},
};

use super::{
    macos::{CanvasSurface, Placement},
    BrowserPresentationError as Error, DesktopApp, LayerBinding,
};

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

    fn bound_canvas_bounds(&mut self, binding: &LayerBinding) -> Option<Rect> {
        let state = self.host.editor_state();
        if !browser_layer::design_available(state)
            || browser_canvas::covered(state)
            || self.browser_presentation.sidebar.covers_canvas()
            || self.active_page_paint_identity() != binding.page
            || state.document_generation() != binding.generation
            || browser_layer::canvas_slot(state, &binding.selection)
                .and_then(browser_layer::source)
                .as_ref()
                != Some(&binding.source)
        {
            return None;
        }
        Some(
            self.host
                .layout_scene()
                .active_page()?
                .find(binding.selection.as_str())?
                .bounds,
        )
    }

    fn inline_surface(
        &mut self,
        bounds: Rect,
        live: bool,
        id: &op_editor_core::NodeId,
    ) -> Option<CanvasSurface> {
        let (w, h) = (self.viewport_width, self.viewport_height);
        let (state, scene) = self.host.editor_state_mut_and_layout_scene();
        let page = browser_canvas::placement(state, bounds, w, h)?;
        let frame = if live {
            page.chrome_bounds(
                op_editor_ui::widgets::host_canvas_geometry::usable_canvas_rect(state, w, h),
            )
        } else {
            page.clip
        };
        let selected = state.selection_count() == 1 && &state.selection.anchor == id;
        let handle = browser_canvas::browsable_handle(state, scene, w, h)
            .and_then(|(hover, rect)| (&hover == id).then_some(rect));
        let expand = selected
            .then(|| browser_canvas::preview_button(page))
            .flatten();
        Some(CanvasSurface {
            page,
            cutouts: browser_canvas::floating_chrome(state, w, h, frame),
            frame,
            live,
            handle,
            expand,
        })
    }

    pub(super) fn sync_inline_browser(&mut self, activation: Option<InlineActivation>) {
        if let Some((_, browser)) = self.browser_presentation.inline.as_ref() {
            let state = self.host.editor_state();
            let keep = !self.browser_presentation.active()
                && browser_layer::design_available(state)
                && !browser_canvas::covered(state)
                && !self.browser_presentation.sidebar.covers_canvas()
                && !browser.native.modal_is_open()
                && self.browser_navigation_policy() == browser.policy;
            let stays_interactive = browser.binding.as_ref().is_some_and(|binding| {
                self.browser_layer_binding(&binding.source).as_ref() == Some(binding)
                    && browser_layer::can_preview_inline(state)
            });
            if !keep {
                self.park_inline_browser();
            } else if browser.native.canvas_live() && !stays_interactive {
                self.exit_inline_browser(None);
            }
        }
        if let Some(activation) = activation.filter(|_| !self.browser_presentation.active()) {
            if let Err(error) = self.preview_browser_inline(activation) {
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
        self.restore_passive_browser();
        self.sync_inline_chrome();
    }

    fn restore_passive_browser(&mut self) {
        let presentation = &self.browser_presentation;
        if presentation.active() || presentation.inline.is_some() || presentation.parked.is_empty()
        {
            return;
        }
        let state = self.host.editor_state();
        let Some(source) = browser_layer::selected_slot(state).and_then(browser_layer::source)
        else {
            return;
        };
        let Some(binding) = self.browser_layer_binding(&source) else {
            return;
        };
        let policy = self.browser_navigation_policy();
        let Some(at) = presentation.parked.iter().rposition(|(_, guest)| {
            guest.binding.as_ref() == Some(&binding)
                && guest.policy == policy
                && !guest.native.modal_is_open()
        }) else {
            return;
        };
        let Some(bounds) = self.inline_bounds() else {
            return;
        };
        let Some(surface) = self.inline_surface(bounds, false, &binding.selection) else {
            return;
        };
        // Reattach only the already-open guest. Selection alone never starts
        // a new request or focuses the website after a page switch.
        let (id, mut guest) = self.browser_presentation.parked.remove(at);
        if guest
            .native
            .mount(Placement::Canvas(surface), false)
            .is_ok()
        {
            self.browser_presentation.inline = Some((id, guest));
        } else {
            self.browser_presentation.park(id, guest, false);
        }
    }

    fn preview_browser_inline(&mut self, activation: InlineActivation) -> Result<(), Error> {
        if self
            .browser_presentation
            .inline
            .as_ref()
            .is_some_and(|(_, browser)| browser.native.canvas_live())
        {
            return Ok(());
        }
        let bounds = self.inline_bounds().ok_or(Error::CanvasUnavailable)?;
        let (w, h) = (self.viewport_width, self.viewport_height);
        let camera = activation
            .fit
            .then(|| browser_canvas::fit(self.host.editor_state_mut(), bounds, w, h))
            .flatten();
        let result = self.mount_inline_browser(activation.source, bounds);
        if let (Err(_), Some(camera)) = (&result, camera) {
            camera.restore(self.host.editor_state_mut());
        }
        result
    }

    fn mount_inline_browser(&mut self, source: BrowserSource, bounds: Rect) -> Result<(), Error> {
        let binding = self
            .browser_layer_binding(&source)
            .ok_or(Error::IneligibleSelection)?;
        let surface = self
            .inline_surface(bounds, true, &binding.selection)
            .ok_or(Error::CanvasUnavailable)?;
        let policy = self.browser_navigation_policy();
        let preview = browser_layer::selected_browser(self.host.editor_state())
            .and_then(browser_layer::properties)
            .map_or_else(Default::default, super::sidebar_layout::Preview::from);
        // The passive guest is already in the same view hierarchy. Update its
        // layout and input ownership without taking it through the parked pool.
        if let Some((_, browser)) = self.browser_presentation.inline.as_mut() {
            if browser.binding.as_ref() == Some(&binding) && browser.policy == policy {
                browser.update_authored_preview(preview);
                browser.native.mount(Placement::Canvas(surface), false)?;
                browser.native.focus(false);
                self.finish_inline_transition();
                return Ok(());
            }
        }
        if let Some((id, browser)) = self.browser_presentation.inline.take() {
            self.browser_presentation.park(id, browser, false);
        }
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
        if let Err(error) = browser.native.mount(Placement::Canvas(surface), false) {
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
        self.finish_inline_transition();
        Ok(())
    }

    pub(super) fn layout_inline_browser(&mut self) {
        let Some((_, browser)) = self.browser_presentation.inline.as_ref() else {
            return;
        };
        let live = browser.native.canvas_live();
        let surface = browser.binding.clone().and_then(|binding| {
            let state = self.host.editor_state();
            let preview = browser_layer::canvas_slot(state, &binding.selection)
                .and_then(browser_layer::properties)
                .map_or_else(Default::default, super::sidebar_layout::Preview::from);
            let bounds = self.bound_canvas_bounds(&binding)?;
            Some((
                self.inline_surface(bounds, live, &binding.selection)?,
                preview,
            ))
        });
        if let Some((surface, preview)) = surface {
            if let Some((_, browser)) = self.browser_presentation.inline.as_mut() {
                browser.update_authored_preview(preview);
                browser.native.layout(Placement::Canvas(surface));
            }
        } else {
            self.park_inline_browser();
        }
    }

    pub(super) fn exit_inline_browser(&mut self, expected: Option<u64>) {
        let Some((id, browser)) = self.browser_presentation.inline.as_ref() else {
            return;
        };
        if expected.is_some_and(|expected| *id != expected) || !browser.native.canvas_live() {
            return;
        }
        let (id, binding) = (*id, browser.binding.clone());
        browser.native.leave_canvas_interaction();
        self.cancel_inline_capture(id);
        let surface = binding.and_then(|binding| {
            let bounds = self.bound_canvas_bounds(&binding)?;
            self.inline_surface(bounds, false, &binding.selection)
        });
        if let Some(surface) = surface {
            if let Some((_, browser)) = self.browser_presentation.inline.as_ref() {
                browser.native.layout(Placement::Canvas(surface));
            }
        } else {
            self.park_inline_browser();
        }
        self.refresh_design_cursor();
        self.finish_inline_transition();
    }

    fn park_inline_browser(&mut self) {
        if let Some((id, browser)) = self.browser_presentation.inline.take() {
            browser.native.leave_canvas_interaction();
            self.cancel_inline_capture(id);
            self.browser_presentation.park(id, browser, true);
            self.refresh_design_cursor();
            self.finish_inline_transition();
        }
    }

    fn finish_inline_transition(&mut self) {
        self.sync_inline_chrome();
        self.pending_cursor_move = None;
        self.sync_native_ime();
        self.request_redraw(true);
    }

    fn sync_inline_chrome(&mut self) {
        let live = self
            .browser_presentation
            .inline
            .as_ref()
            .is_some_and(|(_, browser)| browser.native.canvas_live());
        self.host.sync_browser_canvas_chrome(live);
    }

    pub(super) fn browser_inline_filters(&mut self, event: &WindowEvent) -> bool {
        let Some((_, browser)) = self.browser_presentation.inline.as_ref() else {
            return false;
        };
        if !browser.native.canvas_live() {
            return false;
        }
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
