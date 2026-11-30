//! Surface state and recent visits are scoped to the retained WKWebView.

use objc2::DeclaredClass;
use objc2_app_kit::NSButton;
use objc2_foundation::NSString;
use objc2_web_kit::WKWebView;
use url::Url;

use super::{
    super::controls::{RecentPage, Surface, MAX_RECENT},
    local::parsed_url,
    Delegate, Mode, Phase,
};

impl Delegate {
    pub(super) fn sync_navigation(&self, web: &WKWebView) {
        let state = self.ivars();
        let Some(toolbar) = self.toolbar() else {
            return;
        };
        let ready = self.accepting_navigation();
        // SAFETY: AppKit controls and WebKit state are accessed on the main
        // thread. Do not replace the current native text editor's draft.
        unsafe {
            toolbar.address.setEnabled(self.address_enabled());
            toolbar.back.setEnabled(ready && web.canGoBack());
            toolbar.forward.setEnabled(ready && web.canGoForward());
            toolbar.reload.setEnabled(self.can_reload(web));
            if self.mode() == Some(Mode::Sidebar) {
                toolbar.set_history_enabled(ready);
            }
            if toolbar.address.currentEditor().is_none() {
                let requested = || {
                    state
                        .requested
                        .borrow()
                        .as_ref()
                        .and_then(|url| parsed_url(url))
                        .map(|url| NSString::from_str(&state.local.display(&url)))
                };
                let committed = || {
                    self.current_address(web)
                        .map(|url| NSString::from_str(&state.local.display(&url)))
                };
                let phase = state.phase.borrow();
                let address = if self.mode() == Some(Mode::Sidebar) && state.show_start.get() {
                    None
                } else if matches!(*phase, Phase::Loading | Phase::Failed(_)) {
                    requested().or_else(committed)
                } else {
                    committed().or_else(requested)
                }
                .or_else(|| {
                    state
                        .initial
                        .borrow()
                        .as_ref()
                        .map(|input| NSString::from_str(&state.local.display(input.url())))
                });
                let address = address.unwrap_or_else(|| NSString::from_str(""));
                if toolbar.address.stringValue() != address {
                    toolbar.address.setStringValue(&address);
                }
            }
        }
        self.sync_surface(web);
        self.sync_sidebar_controls();
    }

    pub(super) fn can_reload(&self, web: &WKWebView) -> bool {
        self.accepting_navigation()
            && (self.ivars().requested.borrow().is_some() || self.current_address(web).is_some())
    }

    pub(super) fn address_enabled(&self) -> bool {
        let state = self.ivars();
        state.live.get() && (state.ready.get() || matches!(*state.phase.borrow(), Phase::Preparing))
    }

    pub(super) fn page_visible(&self) -> bool {
        let state = self.ivars();
        state.page_loaded.get()
            && matches!(*state.phase.borrow(), Phase::Page)
            && !state.show_start.get()
    }

    pub(super) fn set_phase(&self, web: &WKWebView, phase: Phase) {
        let state = self.ivars();
        if *state.phase.borrow() == phase {
            self.sync_navigation(web);
            return;
        }
        state.phase.replace(phase);
        state.notice.replace((String::new(), false));
        self.sync_navigation(web);
    }

    pub(super) fn set_notice(&self, text: &str, warning: bool) {
        self.ivars().notice.replace((text.to_owned(), warning));
        if let Some(web) = self.ivars().web.load() {
            self.sync_surface(&web);
        }
    }

    pub(super) fn sync_surface(&self, _web: &WKWebView) {
        let Some(toolbar) = self.toolbar() else {
            return;
        };
        let state = self.ivars();
        let phase = state.phase.borrow();
        let sidebar = self.mode() == Some(Mode::Sidebar);
        let surface = match &*phase {
            _ if sidebar && state.show_start.get() => Surface::Start,
            Phase::Preparing if sidebar && state.initial.borrow().is_none() => Surface::Start,
            Phase::Preparing => Surface::Preparing,
            Phase::Start => Surface::Start,
            Phase::Loading if sidebar && state.displayed_page.get() => Surface::Page,
            Phase::Loading => Surface::Loading,
            Phase::Failed(message) => Surface::Failed(message),
            Phase::Page => Surface::Page,
        };
        let notice = state.notice.borrow();
        // Keep the remote WebKit layer attached and visible to its compositor.
        // Start/error surfaces cover it rather than suspending and resuming it.
        // Once a page has rendered, provisional navigation only updates chrome.
        let loading_page = matches!(*phase, Phase::Loading) && matches!(surface, Surface::Page);
        let notice = if loading_page {
            ("Loading…", false)
        } else {
            (notice.0.as_str(), notice.1)
        };
        toolbar.show(
            surface,
            &state.recent.borrow(),
            self.address_enabled(),
            notice,
            state.capture_busy.get(),
        );
    }

    pub(super) fn focus_web(&self, web: &WKWebView) {
        if self.mode() == Some(Mode::Present) || self.page_visible() {
            if let Some(window) = web.window() {
                window.makeFirstResponder(Some(web));
            }
        }
    }

    pub(super) fn toggle_start_surface(&self) {
        let state = self.ivars();
        if !self.start_switch_available() {
            return;
        }
        if let Some(web) = state.web.load() {
            if state.show_start.get() {
                self.leave_start(&web);
                self.focus_web(&web);
            } else {
                self.clear_pick();
                state.show_start.set(true);
                state.notice.replace((String::new(), false));
                self.sync_navigation(&web);
            }
        }
    }

    pub(super) fn start_switch_available(&self) -> bool {
        self.mode() == Some(Mode::Sidebar)
            && self.accepting_navigation()
            && matches!(*self.ivars().phase.borrow(), Phase::Page | Phase::Failed(_))
    }

    pub(super) fn leave_start(&self, web: &WKWebView) {
        if self.ivars().show_start.replace(false) {
            self.sync_navigation(web);
        }
    }

    pub(in crate::browser_presentation::macos) fn current_address(
        &self,
        web: &WKWebView,
    ) -> Option<Url> {
        // SAFETY: the URL belongs to this main-thread WKWebView only.
        let url = unsafe { web.URL() }?;
        self.check_frame(Some(&url), true).ok()?;
        parsed_url(&url)
    }

    pub(super) fn record_recent(&self, web: &WKWebView) {
        let Some(url) = self.current_address(web) else {
            return;
        };
        // SAFETY: only finished, validated pages are remembered and the
        // list is discarded with this browsing session, never written out.
        let title = unsafe { web.title() }.map(|s| s.to_string());
        let title = page_title(title.as_deref(), &url);
        let mut entries = self.ivars().recent.borrow_mut();
        entries.retain(|page| page.url != url);
        entries.insert(0, RecentPage { url, title });
        entries.truncate(MAX_RECENT);
    }

    pub(super) fn open_recent_page(&self, button: &NSButton) {
        let state = self.ivars();
        if self.mode() != Some(Mode::Sidebar)
            || !self.accepting_navigation()
            || !state.show_start.get()
        {
            return;
        }
        // SAFETY: the sender is a native row tagged with the live slot index.
        let index = unsafe { button.tag() } as usize;
        let address = state
            .recent
            .borrow()
            .get(index)
            .map(|page| page.url.clone());
        if let (Some(web), Some(address)) = (state.web.load(), address) {
            let live_page = matches!(*state.phase.borrow(), Phase::Page);
            if live_page && self.current_address(&web).as_ref() == Some(&address) {
                self.leave_start(&web);
            } else {
                let chosen = unsafe {
                    objc2_foundation::NSURL::URLWithString(&NSString::from_str(address.as_str()))
                };
                if let Some(chosen) = chosen {
                    self.load_url(&web, chosen);
                }
            }
            self.focus_web(&web);
        }
    }
}

pub(super) fn page_title(title: Option<&str>, url: &Url) -> String {
    let mut host = url.host_str().unwrap_or("Website").to_owned();
    if let Some(port) = url.port() {
        host.push_str(&format!(":{port}"));
    }
    let title: String = title
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    let title = title.trim();
    if title.is_empty() || title == host {
        host
    } else {
        format!("{title} — {host}")
    }
}
