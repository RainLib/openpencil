//! Host-owned Browser presentation. Only explicit, validated requests reach
//! WebKit, and everything below this boundary is outside the document.

use op_editor_core::browser_layer;
#[cfg(target_os = "macos")]
use op_editor_core::browser_layer::BrowserSource;
use winit::{event::WindowEvent, window::Window};

use crate::DesktopApp;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod policy;

#[cfg(target_os = "macos")]
#[derive(Debug, thiserror::Error)]
pub(crate) enum BrowserPresentationError {
    #[error("Present Browser needs a supported macOS WebKit version.")]
    UnsupportedWebKit,
    #[error("The editor's AppKit window is not ready for Browser presentation.")]
    WindowUnavailable,
    #[error("Exit the current Browser presentation first.")]
    AlreadyPresenting,
    #[error("Select one supported Browser layer on the Design canvas first.")]
    IneligibleSelection,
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
    next_id: u64,
}

#[cfg(target_os = "macos")]
struct ActiveBrowser {
    native: macos::Session,
    page: crate::PaintedPageIdentity,
    selection: op_editor_core::NodeId,
    source: BrowserSource,
    policy: policy::NavigationPolicy,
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
    fn close(&mut self, expected: Option<u64>, restore_focus: bool) -> bool {
        if let Some(active) = take_matching(&mut self.active, expected) {
            active.native.close(restore_focus);
            return true;
        }
        false
    }

    pub(crate) fn shutdown(&mut self) {
        self.available = false;
        #[cfg(target_os = "macos")]
        self.close(None, false);
    }
}

#[cfg(target_os = "macos")]
fn take_matching<T>(slot: &mut Option<(u64, T)>, expected: Option<u64>) -> Option<T> {
    if expected.is_some_and(|id| slot.as_ref().is_none_or(|(active, _)| *active != id)) {
        return None;
    }
    slot.take().map(|(_, session)| session)
}

impl DesktopApp {
    /// Look up native capability once per window, not per input event.
    pub(crate) fn initialize_browser_presentation(&mut self) {
        self.browser_presentation.available = self
            .window
            .as_ref()
            .is_some_and(BrowserPresentation::available);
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
        let window = self.window.as_ref().ok_or(Error::WindowUnavailable)?;
        let state = self.host.editor_state();
        let slot = selected_slot(state).ok_or(Error::IneligibleSelection)?;
        if op_editor_core::browser_layer::source(slot).as_ref() != Some(&source) {
            return Err(Error::IneligibleSelection);
        }
        let selection = state.selection.anchor.clone();
        let page = self.active_page_paint_identity();
        let policy = self.browser_navigation_policy();
        let proxy = self
            .mcp_wake_proxy
            .clone()
            .ok_or(Error::WindowUnavailable)?;
        let id = self.browser_presentation.next_id;
        self.browser_presentation.next_id = id.wrapping_add(1);
        let native = macos::Session::open(window, &source, policy.clone(), move || {
            let _ = proxy.send_event(crate::DesktopEvent::BrowserPresentationExit(id));
        })?;
        // AccessKit replaces the canvas NSView's accessibility children.
        // Let AppKit expose the real Browser controls while mounted.
        self.a11y.take();
        native.focus();
        self.pending_cursor_move = None;
        self.browser_presentation.active = Some((
            id,
            ActiveBrowser {
                native,
                page,
                selection,
                source,
                policy,
            },
        ));
        self.sync_native_ime();
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn exit_browser_presentation(&mut self, expected: Option<u64>) {
        if self.browser_presentation.close(expected, true) {
            if let Some((x, y)) = self
                .window
                .as_ref()
                .and_then(crate::drag_cursor::window_cursor_position)
            {
                (self.cursor_x, self.cursor_y) = (x, y);
            }
            self.install_editor_a11y();
            self.sync_native_ime();
            self.request_redraw(true);
        }
    }

    /// Close if an independent host event replaced the selection/document
    /// or changed the service boundary while WebKit owned this viewport.
    pub(crate) fn maintain_browser_presentation(&mut self) {
        let state = self.host.editor_state_mut();
        state
            .editor_ui
            .editor_navigation
            .browser_presentation
            .available = self.browser_presentation.available;
        let source = browser_layer::take_presentation_request(state);
        #[cfg(target_os = "macos")]
        self.sync_active_browser(source);
        #[cfg(not(target_os = "macos"))]
        let _ = source;
    }

    #[cfg(target_os = "macos")]
    fn sync_active_browser(&mut self, source: Option<BrowserSource>) {
        if let Some((_, active)) = self.browser_presentation.active.as_ref() {
            let state = self.host.editor_state();
            if state.selection.anchor != active.selection
                || self.active_page_paint_identity() != active.page
                || selected_slot(state)
                    .and_then(browser_layer::source)
                    .as_ref()
                    != Some(&active.source)
                || self.browser_navigation_policy() != active.policy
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
fn selected_slot(
    state: &op_editor_core::EditorState,
) -> Option<&jian_ops_schema::node::frame::RectangleNode> {
    if browser_layer::interactive_canvas_available(state) {
        browser_layer::selected_slot(state)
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
        let mut slot = None;
        assert_eq!(take_matching::<&str>(&mut slot, None), None);
        slot = Some((4, "owner"));
        assert_eq!(take_matching(&mut slot, Some(3)), None);
        assert_eq!(take_matching(&mut slot, Some(4)), Some("owner"));
        assert_eq!(take_matching(&mut slot, Some(4)), None);
        slot = Some((5, "replacement"));
        assert_eq!(take_matching(&mut slot, Some(4)), None);
        assert_eq!(take_matching(&mut slot, None), Some("replacement"));
        assert_eq!(take_matching(&mut slot, None), None);
    }
}
