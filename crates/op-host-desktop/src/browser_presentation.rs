//! Host-owned WebKit sidebar and presentation. Only explicit, validated
//! requests create native sessions, separate from authored Browser layers.

use op_editor_core::browser_layer;
#[cfg(target_os = "macos")]
use op_editor_core::browser_layer::BrowserSource;
use winit::{event::WindowEvent, window::Window};

use crate::DesktopApp;

#[cfg(target_os = "macos")]
mod canvas;
#[cfg(target_os = "macos")]
mod capture_source;
#[cfg(target_os = "macos")]
mod local_preview;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod policy;
#[cfg(target_os = "macos")]
mod sidebar;
#[cfg(target_os = "macos")]
mod sidebar_capture;
#[cfg(target_os = "macos")]
mod sidebar_chat_context;

#[cfg(target_os = "macos")]
pub(crate) fn note_unavailable_browser_fonts(host: &mut op_host_native::WidgetHostNative) {
    if op_host_services::doc_io::browser_fonts::has_missing_assets(host.editor_state()) {
        let now = host.now_ms();
        host.editor_state_mut().editor_ui.show_toast(
            "Some Browser font assets are missing or invalid. Text may use fallback fonts.",
            Vec::new(),
            op_editor_core::editor_toast::EditorToastLevel::Warn,
            now,
        );
    }
}
#[cfg(any(target_os = "macos", test))]
mod sidebar_layout;
#[cfg(any(target_os = "macos", test))]
mod sidebar_window_geometry;

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Canvas,
    Present,
    Sidebar,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureKind {
    Editable,
    Visible,
    Page,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug)]
pub(crate) enum BrowserAction {
    Close,
    OpenSidebar,
    PresentCanvas,
    CanvasDevice(Option<&'static str>),
    ToggleExpanded,
    Resize(u16),
    Capture(CaptureKind),
    PickerStarted(u64),
    PickerContextChanged(u64),
}

#[cfg(target_os = "macos")]
#[derive(Debug, thiserror::Error)]
pub(crate) enum BrowserPresentationError {
    #[error("Browser needs a supported macOS WebKit version.")]
    UnsupportedWebKit,
    #[error("The editor's AppKit window is not ready for Browser.")]
    WindowUnavailable,
    #[error("Exit the current Browser presentation first.")]
    AlreadyPresenting,
    #[error("Select one supported Browser layer on the Design canvas first.")]
    IneligibleSelection,
    #[error("The Browser layer has no visible space on the canvas.")]
    CanvasUnavailable,
    #[error("The Browser's private navigation policy could not be prepared.")]
    PolicyUnavailable,
    #[error("The Browser's keyboard controls could not be installed.")]
    KeyboardUnavailable,
    #[error(transparent)]
    Navigation(#[from] policy::NavigationDenial),
}

#[derive(Default)]
pub(crate) struct BrowserPresentation {
    available: bool,
    #[cfg(target_os = "macos")]
    active: Option<(u64, ActiveBrowser)>,
    #[cfg(target_os = "macos")]
    inline: Option<(u64, ActiveBrowser)>,
    #[cfg(target_os = "macos")]
    next_id: u64,
    #[cfg(target_os = "macos")]
    sidebar: sidebar::Sidebar,
    #[cfg(target_os = "macos")]
    parked: Vec<(u64, ActiveBrowser)>,
    #[cfg(target_os = "macos")]
    document_font_catalog: Option<(
        op_editor_core::browser_fonts::BrowserFonts,
        std::sync::Arc<Vec<String>>,
    )>,
}

#[cfg(target_os = "macos")]
struct ActiveBrowser {
    native: macos::Session,
    binding: Option<LayerBinding>,
    policy: policy::NavigationPolicy,
    authored_preview: sidebar_layout::Preview,
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, PartialEq, Eq)]
struct LayerBinding {
    page: crate::PaintedPageIdentity,
    generation: u64,
    selection: op_editor_core::NodeId,
    source: BrowserSource,
}

impl BrowserPresentation {
    fn available(window: &Window) -> bool {
        #[cfg(target_os = "macos")]
        {
            macos::available(window)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = window;
            false
        }
    }

    pub(crate) fn active(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.active.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    #[cfg(target_os = "macos")]
    fn park(&mut self, id: u64, mut browser: ActiveBrowser, restore_focus: bool) {
        browser.native.unmount(restore_focus);
        self.parked.push((id, browser));
        const MAX_PARKED: usize = 4;
        if self.parked.len() > MAX_PARKED {
            self.parked.remove(0);
        }
    }

    pub(crate) fn shutdown(&mut self) {
        self.available = false;
        #[cfg(target_os = "macos")]
        {
            self.active.take();
            self.inline.take();
            self.parked.clear();
            self.sidebar = Default::default();
        }
    }

    pub(crate) fn owns_native_focus(&self) -> bool {
        if self.active() {
            return true;
        }
        #[cfg(target_os = "macos")]
        if let Some((_, browser)) = self.inline.as_ref() {
            if browser.native.owns_focus() {
                return true;
            }
        }
        #[cfg(target_os = "macos")]
        if let Some((_, browser)) = self.sidebar.session.as_ref() {
            return browser.native.owns_focus();
        }
        false
    }
}

#[cfg(target_os = "macos")]
fn take_matching_entry<T>(slot: &mut Option<(u64, T)>, expected: Option<u64>) -> Option<(u64, T)> {
    if expected.is_some_and(|id| slot.as_ref().is_none_or(|(active, _)| *active != id)) {
        return None;
    }
    slot.take()
}

impl DesktopApp {
    #[cfg(target_os = "macos")]
    pub(crate) fn browser_document_families(&mut self) -> Option<std::sync::Arc<Vec<String>>> {
        let fonts = &self.host.editor_state().browser_fonts;
        let cache = &mut self.browser_presentation.document_font_catalog;
        if fonts.is_empty() {
            cache.take();
            return None;
        }
        if let Some((known, families)) = cache.as_ref() {
            if known.same_snapshot(fonts) {
                return Some(families.clone());
            }
        }
        let families = std::sync::Arc::new(
            op_host_services::doc_io::browser_fonts::document_families(fonts),
        );
        *cache = Some((fonts.clone(), families.clone()));
        Some(families)
    }

    /// Look up native capability once per window, not per input event.
    pub(crate) fn initialize_browser_presentation(&mut self) {
        self.browser_presentation.available = self
            .window
            .as_ref()
            .is_some_and(BrowserPresentation::available);
        #[cfg(target_os = "macos")]
        {
            self.browser_presentation.sidebar.available =
                self.window.as_ref().is_some_and(macos::sidebar_available);
        }
        self.maintain_browser_presentation();
    }

    /// Consume a single explicit shared request. No selection, viewport,
    /// revision or undo writes belong to mounting the native view.
    #[cfg(target_os = "macos")]
    fn present_browser(&mut self, source: BrowserSource) -> Result<(), BrowserPresentationError> {
        use BrowserPresentationError as Error;

        if self.browser_presentation.active() {
            return Err(Error::AlreadyPresenting);
        }
        let binding = self
            .browser_layer_binding(&source)
            .ok_or(Error::IneligibleSelection)?;
        let policy = self.browser_navigation_policy();
        let return_to_sidebar = self
            .browser_presentation
            .sidebar
            .session
            .as_ref()
            .is_some_and(|(_, browser)| {
                browser.binding.as_ref() == Some(&binding) && browser.policy == policy
            });
        let (id, mut browser) = self.acquire_browser(Some(binding), policy)?;
        if let Some((_, sidebar)) = self.browser_presentation.sidebar.session.as_mut() {
            sidebar.native.unmount(false);
        }
        let handoff = self.browser_presentation.sidebar.available;
        browser
            .native
            .set_document_path(self.current_path.as_deref());
        if let Err(error) = browser.native.mount(macos::Placement::Present, handoff) {
            if return_to_sidebar {
                self.browser_presentation.sidebar.session = Some((id, browser));
            } else {
                self.browser_presentation.park(id, browser, true);
            }
            return Err(error);
        }
        self.browser_presentation.sidebar.return_after_present = return_to_sidebar;
        // AccessKit replaces the editor NSView's accessibility children.
        // Let AppKit expose fullscreen Browser controls while mounted.
        self.a11y.take();
        browser.native.focus(false);
        self.pending_cursor_move = None;
        self.browser_presentation.active = Some((id, browser));
        self.sync_native_ime();
        self.request_redraw(true);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn acquire_browser(
        &mut self,
        binding: Option<LayerBinding>,
        policy: policy::NavigationPolicy,
    ) -> Result<(u64, ActiveBrowser), BrowserPresentationError> {
        use BrowserPresentationError as Error;
        let preview = binding.as_ref().map_or(Default::default(), |_| {
            browser_layer::selected_browser(self.host.editor_state())
                .and_then(browser_layer::properties)
                .map_or_else(Default::default, sidebar_layout::Preview::from)
        });
        let browser = &mut self.browser_presentation;
        if browser
            .inline
            .as_ref()
            .is_some_and(|(_, session)| session.matches(&binding, &policy))
        {
            let (id, mut session) = browser.inline.take().expect("matching canvas Browser");
            session.native.unmount(true);
            session.update_authored_preview(preview);
            return Ok((id, session));
        }
        if browser
            .sidebar
            .session
            .as_ref()
            .is_some_and(|(_, session)| session.matches(&binding, &policy))
        {
            let (id, mut session) = browser.sidebar.session.take().expect("matching sidebar");
            session.update_authored_preview(preview);
            return Ok((id, session));
        }
        if let Some(index) = browser
            .parked
            .iter()
            .rposition(|(_, session)| session.matches(&binding, &policy))
        {
            let (id, mut session) = browser.parked.remove(index);
            session.update_authored_preview(preview);
            return Ok((id, session));
        }
        let window = self.window.as_ref().ok_or(Error::WindowUnavailable)?;
        let proxy = self
            .mcp_wake_proxy
            .clone()
            .ok_or(Error::WindowUnavailable)?;
        let id = browser.next_id;
        browser.next_id = id.wrapping_add(1);
        let source = binding.as_ref().map(|binding| binding.source.url());
        let native = macos::Session::new(
            window,
            source,
            policy.clone(),
            preview,
            move |mode, action| {
                let _ = proxy.send_event(crate::DesktopEvent::BrowserUi(id, mode, action));
            },
        )?;
        Ok((
            id,
            ActiveBrowser {
                native,
                binding,
                policy,
                authored_preview: preview,
            },
        ))
    }

    #[cfg(target_os = "macos")]
    fn browser_layer_binding(&self, source: &BrowserSource) -> Option<LayerBinding> {
        let state = self.host.editor_state();
        let selected = browser_layer::selected_browser(state).and_then(browser_layer::source)?;
        (selected == *source).then(|| LayerBinding {
            page: self.active_page_paint_identity(),
            generation: state.document_generation(),
            selection: state.selection.anchor.clone(),
            source: source.clone(),
        })
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn exit_browser_presentation(&mut self, expected: Option<u64>) {
        if let Some((id, mut active)) =
            take_matching_entry(&mut self.browser_presentation.active, expected)
        {
            let sidebar = &mut self.browser_presentation.sidebar;
            if std::mem::take(&mut sidebar.return_after_present) {
                active.native.unmount(true);
                sidebar.session = Some((id, active));
            } else {
                self.browser_presentation.park(id, active, true);
            }
            self.restore_design_after_browser();
        }
    }

    #[cfg(target_os = "macos")]
    fn restore_design_after_browser(&mut self) {
        self.refresh_design_cursor();
        self.install_editor_a11y();
        self.sync_native_ime();
        self.request_redraw(true);
    }

    #[cfg(target_os = "macos")]
    fn refresh_design_cursor(&mut self) {
        if let Some((x, y)) = self
            .window
            .as_ref()
            .and_then(crate::drag_cursor::window_cursor_position)
        {
            (self.cursor_x, self.cursor_y) = (x, y);
        }
    }

    pub(crate) fn update_browser_viewport(&mut self) -> bool {
        #[cfg(target_os = "macos")]
        if !self.sync_sidebar_window_frame() {
            return false;
        }
        #[cfg(target_os = "macos")]
        let width = self
            .browser_sidebar_partition()
            .map_or(self.window_content_width, |split| split.editor);
        #[cfg(not(target_os = "macos"))]
        let width = self.window_content_width;
        let previous = std::mem::replace(&mut self.viewport_width, width);
        if previous == width {
            return false;
        }
        if self.host.preview_active() {
            // The OS window may not emit Resized when Play reclaims a docked
            // stage. Retarget the device frame and preserve the camera's
            // center relative to the resized stage, without editing the design.
            if let Some(camera) = self
                .host
                .editor_state_mut()
                .editor_ui
                .preview
                .canvas_camera
                .as_mut()
            {
                camera.pan_x += (width - previous) * 0.5;
            }
            self.host.preview_resize(width, self.viewport_height);
        }
        true
    }

    pub(crate) fn persistent_window_state(&self) -> crate::window_state::WindowState {
        #[cfg(target_os = "macos")]
        if let Some(geometry) = self.browser_presentation.sidebar.dock.saved_state() {
            return geometry.clone();
        }
        crate::window_state::WindowState::from_window_physical(
            self.win_pos,
            self.win_size,
            self.dpi,
            self.win_maximized,
        )
    }

    pub(crate) fn layout_browser_after_paint(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some((_, browser)) = self.browser_presentation.active.as_ref() {
            browser.native.layout(macos::Placement::Present);
        } else {
            self.mount_browser_sidebar();
            self.layout_inline_browser();
        }
    }

    /// Close if an independent host event replaced the selection/document
    /// or changed the service boundary while WebKit owned this viewport.
    pub(crate) fn maintain_browser_presentation(&mut self) {
        #[cfg(not(target_os = "macos"))]
        let now = self.host.now_ms();
        let state = self.host.editor_state_mut();
        state
            .editor_ui
            .editor_navigation
            .browser_presentation
            .available = self.browser_presentation.available;
        browser_layer::set_inline_capability(state, self.browser_presentation.available);
        if op_editor_ui::widgets::browser_canvas::covered(state) {
            browser_layer::cancel_canvas_body_press(state);
        }
        #[cfg(target_os = "macos")]
        let second_press = browser_layer::hand_off_canvas_body_click(state);
        #[cfg(not(target_os = "macos"))]
        browser_layer::settle_canvas_body_click(state, now);
        let source = browser_layer::take_presentation_request(state);
        let sidebar_request = browser_layer::take_sidebar_request(state);
        let inline_request = browser_layer::take_inline_preview_activation(state);
        #[cfg(target_os = "macos")]
        {
            self.sync_active_browser(source);
            self.consume_sidebar_request(sidebar_request);
            if self.update_browser_viewport() {
                self.request_redraw(true);
            }
            self.sync_inline_browser(inline_request);
            if let (Some((point, deadline)), Some((_, browser))) =
                (second_press, self.browser_presentation.inline.as_ref())
            {
                browser.native.arm_canvas_second_press(
                    point,
                    self.clock_start + std::time::Duration::from_millis(deadline),
                );
            }
            self.reconcile_browser_chat_context();
            let sidebar = &self.browser_presentation.sidebar;
            browser_layer::set_sidebar_capability(
                self.host.editor_state_mut(),
                sidebar.available,
                sidebar.open,
            );
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (source, sidebar_request, inline_request);
            browser_layer::set_sidebar_capability(state, false, false);
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_active_browser(&mut self, source: Option<BrowserSource>) {
        if let Some((_, active)) = self.browser_presentation.active.as_ref() {
            let state = self.host.editor_state();
            if !active.binding.as_ref().is_some_and(|binding| {
                self.browser_layer_binding(&binding.source).as_ref() == Some(binding)
                    && selected_slot(state)
                        .and_then(browser_layer::source)
                        .as_ref()
                        == Some(&binding.source)
            }) || self.browser_navigation_policy() != active.policy
            {
                self.exit_browser_presentation(None);
            }
            return;
        }
        if let Some(source) = source {
            if let Err(error) = self.present_browser(source) {
                tracing::warn!(%error, "could not present the Browser layer");
                let now = self.host.now_ms();
                self.host.editor_state_mut().editor_ui.show_toast(
                    "editorRail.browserPresentationFailed",
                    Vec::new(),
                    op_editor_core::editor_toast::EditorToastLevel::Warn,
                    now,
                );
                self.request_redraw(true);
            }
        }
    }

    /// AppKit already delivers these inputs to native controls and WebKit.
    /// Suppress any corresponding canvas delivery (including file drops).
    pub(crate) fn browser_presentation_filters(&mut self, event: &WindowEvent) -> bool {
        if !self.browser_presentation.active() {
            #[cfg(target_os = "macos")]
            return self.browser_sidebar_filters(event) || self.browser_inline_filters(event);
            #[cfg(not(target_os = "macos"))]
            return false;
        }
        #[cfg(target_os = "macos")]
        if let WindowEvent::KeyboardInput { event, .. } = event {
            use winit::{
                event::ElementState,
                keyboard::{Key, NamedKey},
            };
            if event.state == ElementState::Pressed
                && !event.repeat
                && event.logical_key == Key::Named(NamedKey::Escape)
            {
                // The local AppKit monitor catches Esc even with page/field
                // focus. This also covers Esc dispatched directly to winit.
                self.exit_browser_presentation(None);
            }
            return true;
        }
        !matches!(
            event,
            WindowEvent::CloseRequested
                | WindowEvent::Destroyed
                | WindowEvent::Resized(_)
                | WindowEvent::Moved(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::RedrawRequested
                | WindowEvent::Focused(_)
                | WindowEvent::Occluded(_)
                | WindowEvent::ModifiersChanged(_)
        )
    }

    #[cfg(target_os = "macos")]
    fn browser_navigation_policy(&self) -> policy::NavigationPolicy {
        let daemon_port = std::env::var("OPENPENCIL_SERVE_PORT")
            .ok()
            .and_then(|port| port.parse::<u16>().ok())
            .filter(|port| *port != 0);
        let daemon = daemon_port.and_then(|port| {
            let host =
                std::env::var("OPENPENCIL_SERVE_HOST").unwrap_or_else(|_| "127.0.0.1".into());
            let mut url = url::Url::parse("http://127.0.0.1/").ok()?;
            url.set_host(Some(&host)).ok()?;
            url.set_port(Some(port)).ok()?;
            Some(url)
        });
        let ports = [
            Some(crate::DEFAULT_LIVE_MCP_PORT),
            Some(crate::single_instance::INSTANCE_PORT),
            Some(crate::single_instance::instance_port()),
            Some(
                self.host
                    .editor_state()
                    .editor_ui
                    .agent_settings
                    .mcp_server
                    .port,
            ),
            self.force_live_mcp_port,
            self.mcp_server.as_ref().map(|server| server.port()),
            daemon_port,
        ];
        policy::NavigationPolicy::new(ports.into_iter().flatten(), daemon)
    }
}

#[cfg(target_os = "macos")]
impl ActiveBrowser {
    fn matches(&self, binding: &Option<LayerBinding>, policy: &policy::NavigationPolicy) -> bool {
        self.binding == *binding && self.policy == *policy
    }

    fn update_authored_preview(&mut self, next: sidebar_layout::Preview) {
        if self.authored_preview != next {
            self.native.apply_authored_viewport(next);
            self.authored_preview = next;
        }
    }
}

#[cfg(target_os = "macos")]
fn selected_slot(
    state: &op_editor_core::EditorState,
) -> Option<&jian_ops_schema::node::frame::RectangleNode> {
    if browser_layer::interactive_canvas_available(state) {
        browser_layer::selected_browser(state)
    } else {
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn native_launch_requires_a_configured_design_slot_in_the_supported_mode() {
        let raw = include_str!("../../../tools/r13-browser-host/browser.op");
        let doc = serde_json::from_str(raw).unwrap();
        let mut state = op_editor_core::EditorState::from_document(doc);
        state.editor_ui.home.visible = false;
        assert!(selected_slot(&state).is_none());
        state.set_single_selection(op_editor_core::NodeId::new("browser-slot"));
        let slot = selected_slot(&state).unwrap();
        assert_eq!(
            op_editor_core::browser_layer::source(slot).unwrap().url(),
            "http://127.0.0.1:8741/index.html"
        );
        state.editor_ui.preview.mode = true;
        assert!(selected_slot(&state).is_none());
        state.editor_ui.preview.mode = false;
        state.editor_ui.home.visible = true;
        assert!(selected_slot(&state).is_none());
    }

    #[test]
    fn stale_exit_and_repeated_close_never_take_a_different_session() {
        let take_matching =
            |slot: &mut Option<(u64, &'static str)>, expected| take_matching_entry(slot, expected);
        let mut slot = None;
        assert_eq!(take_matching(&mut slot, None), None);
        slot = Some((4, "owner"));
        assert_eq!(take_matching(&mut slot, Some(3)), None);
        assert_eq!(take_matching(&mut slot, Some(4)), Some((4, "owner")));
        assert_eq!(take_matching(&mut slot, Some(4)), None);
        slot = Some((5, "replacement"));
        assert_eq!(take_matching(&mut slot, Some(4)), None);
        assert_eq!(take_matching(&mut slot, None), Some((5, "replacement")));
        assert_eq!(take_matching(&mut slot, None), None);
    }
}
