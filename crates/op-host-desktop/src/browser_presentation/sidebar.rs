//! Window-scoped Browser sidebar. The editor requests it, but WebKit and the
//! space reserved beside the editor belong to this desktop window.

use op_editor_core::browser_layer::{self, BrowserSidebarRequest};
use winit::event::{ElementState, WindowEvent};

use super::{
    macos::{Placement, WindowDock},
    sidebar_capture::CaptureJob,
    sidebar_chat_context::PickerScope,
    sidebar_layout::{
        editor_partition, preferred_width, Partition, DEFAULT_WIDTH, DIVIDER_GAP, GUTTER,
    },
    ActiveBrowser, BrowserAction, BrowserPresentationError as Error, DesktopApp, LayerBinding,
    Mode,
};

pub(super) struct Sidebar {
    pub(super) available: bool,
    pub(super) open: bool,
    expanded: bool,
    pub(super) return_after_present: bool,
    pub(super) session: Option<(u64, ActiveBrowser)>,
    pub(super) capture: Option<CaptureJob>,
    pub(super) picker_scope: Option<PickerScope>,
    pub(super) dock: WindowDock,
    split: Option<Partition>,
    preferred_width: f32,
    focus_address: Option<bool>,
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            available: false,
            open: false,
            expanded: false,
            return_after_present: false,
            session: None,
            capture: None,
            picker_scope: None,
            dock: WindowDock::default(),
            split: None,
            preferred_width: DEFAULT_WIDTH,
            focus_address: None,
        }
    }
}

impl Sidebar {
    pub(super) fn covers_canvas(&self) -> bool {
        self.open && self.expanded
    }
}

impl DesktopApp {
    pub(super) fn sync_sidebar_window_frame(&mut self) -> bool {
        let Some(window) = self.window.as_ref() else {
            return true;
        };
        let sidebar = &mut self.browser_presentation.sidebar;
        let dock_width =
            f64::from(preferred_width(sidebar.preferred_width).floor() + GUTTER + DIVIDER_GAP);
        let restored = sidebar.dock.sync(
            window,
            sidebar.open || sidebar.return_after_present,
            dock_width,
            || {
                let pos = window.outer_position().ok().map(|pos| (pos.x, pos.y));
                let size = window.inner_size();
                crate::window_state::WindowState::from_window_physical(
                    pos.or(self.win_pos),
                    Some((size.width, size.height)),
                    window.scale_factor() as f32,
                    false,
                )
            },
        );
        if restored {
            self.win_pos = window.outer_position().ok().map(|pos| (pos.x, pos.y));
            let size = window.inner_size();
            self.win_size = Some((size.width, size.height));
            self.win_maximized = false;
        }
        sidebar
            .dock
            .viewport_ready(window, self.window_content_width, self.dpi)
    }

    pub(super) fn consume_sidebar_request(&mut self, request: Option<BrowserSidebarRequest>) {
        use BrowserSidebarRequest::{Show, Toggle};
        if !self.browser_presentation.sidebar.available || self.browser_presentation.active() {
            return;
        }
        if self.browser_presentation.sidebar.session.is_some()
            || !self.browser_presentation.parked.is_empty()
        {
            let policy = self.browser_navigation_policy();
            let state = &mut self.browser_presentation;
            state.parked.retain(|(_, browser)| browser.policy == policy);
            if state
                .sidebar
                .session
                .as_ref()
                .is_some_and(|(_, browser)| browser.policy != policy)
            {
                self.close_sidebar();
                self.browser_presentation.sidebar.session.take();
            }
        }
        match request {
            Some(Toggle) if self.browser_presentation.sidebar.open => self.close_sidebar(),
            Some(Toggle) => {
                if self.browser_presentation.sidebar.session.is_some() {
                    let sidebar = &mut self.browser_presentation.sidebar;
                    sidebar.open = true;
                    sidebar.focus_address = Some(false);
                    self.request_redraw(true);
                } else {
                    self.show_sidebar(None);
                }
            }
            Some(Show(source)) => {
                if let Some(binding) = self.browser_layer_binding(&source) {
                    self.show_sidebar(Some(binding));
                }
            }
            _ => {}
        }
    }

    fn show_sidebar(&mut self, binding: Option<LayerBinding>) {
        let blank = binding.is_none();
        let policy = self.browser_navigation_policy();
        let entry = match self.acquire_browser(binding, policy.clone()) {
            Ok(entry) => entry,
            Err(Error::Navigation(denial)) => {
                // Report why this layer had no safe native page instead of
                // opening an external tab or quietly accepting a service URL.
                let error = denial.to_string();
                if let Some((_, session)) = self.browser_presentation.sidebar.session.as_ref() {
                    session.native.status(&error);
                    self.browser_presentation.sidebar.open = true;
                } else if let Ok(entry) = self.acquire_browser(None, policy) {
                    self.set_sidebar_session(entry, true);
                    if let Some((_, session)) = self.browser_presentation.sidebar.session.as_ref() {
                        session.native.status(&error);
                    }
                }
                self.request_redraw(true);
                return;
            }
            Err(error) => {
                tracing::warn!(%error, "could not open the Browser sidebar");
                return;
            }
        };
        self.set_sidebar_session(entry, blank);
    }

    fn set_sidebar_session(&mut self, entry: (u64, ActiveBrowser), focus_address: bool) {
        let state = &mut self.browser_presentation;
        if let Some((id, old)) = state.sidebar.session.replace(entry) {
            state.park(id, old, true);
        }
        state.sidebar.capture.take();
        state.sidebar.open = true;
        state.sidebar.focus_address = Some(focus_address);
        self.pending_cursor_move = None;
        self.request_redraw(true);
    }

    pub(super) fn close_sidebar(&mut self) {
        let sidebar = &mut self.browser_presentation.sidebar;
        if !std::mem::take(&mut sidebar.open) {
            return;
        }
        sidebar.expanded = false;
        sidebar.capture.take();
        sidebar.focus_address = None;
        if let Some((_, browser)) = sidebar.session.as_mut() {
            browser.native.unmount(true);
        }
        self.update_browser_viewport();
        self.refresh_design_cursor();
        self.sync_native_ime();
        self.request_redraw(true);
    }

    fn sidebar_eligible(&self) -> bool {
        let state = self.host.editor_state();
        let ui = &state.editor_ui;
        ui.professional_canvas_visible()
            && !ui.product_menu.canvas_only
            && !op_editor_ui::widgets::editor_workspace::chat_expanded(state)
            && !state.read_only_canvas()
            && ui.collab.phase == op_editor_core::CollabConnectionPhase::Idle
            && ui.embed == op_editor_core::EmbedHost::None
            && !ui.agent_settings_open
            && !ui.figma_import_open
            && !ui.figma_import_in_progress
            && ui.figma_import_pages.is_empty()
            && !ui.export_dialog_open
            && !ui.missing_fonts_modal_open
            && !ui.login_modal_open
            && !ui.scene_template_center.open
            && ui.editor_navigation.view.is_none()
            && !self.host.linked_library_locate_owns_input()
    }

    pub(super) fn browser_sidebar_partition(&mut self) -> Option<Partition> {
        // Play, like Browser Present, owns the entire already-sized window.
        // Keep the dock's saved geometry and guest so editing restores both.
        let state = self.host.editor_state();
        let ui = &state.editor_ui;
        let owns_window = self.browser_presentation.active()
            || ui.preview.mode
            || ui.home.visible
            || ui.product_menu.canvas_only
            || ui.agent_settings_open
            || ui.editor_chrome_motion.settings(ui.agent_settings_open) > 0.0
            || ui.scene_template_center.open
            || op_editor_ui::widgets::editor_workspace::chat_expanded(state);
        let eligible = self.sidebar_eligible();
        let sidebar = &mut self.browser_presentation.sidebar;
        let split = editor_partition(
            self.window_content_width,
            sidebar.preferred_width,
            sidebar.open,
            sidebar.expanded,
            owns_window,
        );
        // A full-window modal or chat temporarily parks the guest. Keep its
        // navigation, expansion preference and dock width for the return.
        sidebar.split = split.filter(|_| {
            eligible
                && sidebar
                    .session
                    .as_ref()
                    .is_some_and(|(_, browser)| !browser.native.modal_is_open())
        });
        if sidebar.split.is_none() {
            if let Some((_, browser)) = sidebar.session.as_mut() {
                browser.native.unmount(true);
            }
            sidebar.capture.take();
        }
        split
    }

    pub(super) fn mount_browser_sidebar(&mut self) {
        let sidebar = &mut self.browser_presentation.sidebar;
        if !sidebar.open {
            return;
        }
        let (Some(split), Some((_, browser))) = (sidebar.split, sidebar.session.as_mut()) else {
            return;
        };
        browser
            .native
            .set_document_path(self.current_path.as_deref());
        if let Err(error) = browser.native.mount(Placement::Sidebar(split), false) {
            tracing::warn!(%error, "could not attach the Browser sidebar");
            self.close_sidebar();
            return;
        }
        if let Some(address) = sidebar.focus_address.take() {
            browser.native.focus(address);
        }
    }

    pub(crate) fn browser_ui_event(&mut self, id: u64, mode: Mode, action: BrowserAction) {
        match mode {
            Mode::Canvas => {
                if !self
                    .browser_presentation
                    .inline
                    .as_ref()
                    .is_some_and(|(current, browser)| {
                        *current == id && browser.native.canvas_live()
                    })
                {
                    return;
                }
                match action {
                    BrowserAction::Close => self.exit_inline_browser(Some(id)),
                    BrowserAction::PresentCanvas => {
                        let matches_selection = self
                            .browser_presentation
                            .inline
                            .as_ref()
                            .and_then(|(_, browser)| browser.binding.as_ref())
                            .is_some_and(|binding| {
                                self.browser_layer_binding(&binding.source).as_ref()
                                    == Some(binding)
                            });
                        if matches_selection {
                            browser_layer::request_presentation(self.host.editor_state_mut());
                            self.request_redraw(true);
                        }
                    }
                    BrowserAction::OpenSidebar => {
                        browser_layer::request_sidebar_for_selected(self.host.editor_state_mut());
                        self.request_redraw(true);
                    }
                    BrowserAction::CanvasDevice(device) => {
                        if self
                            .host
                            .editor_state_mut()
                            .set_selected_browser_device(device)
                        {
                            self.host.mark_editor_state_dirty();
                            self.request_redraw(true);
                        }
                    }
                    BrowserAction::Capture(kind) if self.browser_presentation.sidebar.available => {
                        self.begin_browser_capture(id, Mode::Canvas, kind);
                    }
                    _ => {}
                }
            }
            Mode::Present => {
                if self
                    .browser_presentation
                    .active
                    .as_ref()
                    .is_none_or(|(current, _)| *current != id)
                {
                    return;
                }
                match action {
                    BrowserAction::Close => self.exit_browser_presentation(Some(id)),
                    BrowserAction::OpenSidebar if self.browser_presentation.sidebar.available => {
                        if let Some((id, mut browser)) = self.browser_presentation.active.take() {
                            browser.native.unmount(true);
                            self.browser_presentation.sidebar.return_after_present = false;
                            self.set_sidebar_session((id, browser), false);
                            self.restore_design_after_browser();
                        }
                    }
                    _ => {}
                }
            }
            Mode::Sidebar => {
                let sidebar = &self.browser_presentation.sidebar;
                if !sidebar.open
                    || !sidebar.session.as_ref().is_some_and(|(current, browser)| {
                        *current == id && browser.native.mounted()
                    })
                {
                    return;
                }
                match action {
                    BrowserAction::Close => self.close_sidebar(),
                    BrowserAction::ToggleExpanded => {
                        let sidebar = &mut self.browser_presentation.sidebar;
                        sidebar.expanded = !sidebar.expanded;
                        self.pending_cursor_move = None;
                        self.request_redraw(true);
                    }
                    BrowserAction::Resize(width) => {
                        let sidebar = &mut self.browser_presentation.sidebar;
                        if !sidebar.expanded {
                            sidebar.preferred_width = f32::from(width);
                            self.request_redraw(true);
                        }
                    }
                    BrowserAction::Capture(kind) => {
                        self.begin_browser_capture(id, Mode::Sidebar, kind)
                    }
                    BrowserAction::PickerStarted(token) => {
                        self.begin_browser_chat_context(id, token)
                    }
                    BrowserAction::PickerContextChanged(token) => {
                        self.update_browser_chat_context(id, token)
                    }
                    BrowserAction::OpenSidebar
                    | BrowserAction::PresentCanvas
                    | BrowserAction::CanvasDevice(_) => {}
                }
            }
        }
    }

    pub(super) fn browser_sidebar_filters(&mut self, event: &WindowEvent) -> bool {
        let Some((_, browser)) = self.browser_presentation.sidebar.session.as_ref() else {
            return false;
        };
        if !browser.native.mounted() {
            return false;
        }
        match event {
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) => browser.native.owns_focus(),
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x as f32 / self.dpi;
                let y = position.y as f32 / self.dpi;
                let Some(split) = self.browser_presentation.sidebar.split else {
                    return false;
                };
                if !split.body_hit(x, y, self.viewport_height) {
                    return false;
                }
                if split.divider_hit(x, y, self.viewport_height) {
                    if let Some(window) = self.window.as_ref() {
                        window.set_cursor(winit::window::CursorIcon::ColResize);
                    }
                }
                // No underlying content/chrome owns a mouse move inside the
                // dock. Leave any pending editor release route intact.
                self.pending_cursor_move = None;
                true
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::PinchGesture { .. }
            | WindowEvent::HoveredFile(_)
            | WindowEvent::DroppedFile(_) => browser.native.contains_pointer(),
            _ => false,
        }
    }
}
