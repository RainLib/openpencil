//! Native viewport settings and generation-bound capture readiness.

use objc2::{rc::Retained, sel, DeclaredClass};
use objc2_foundation::{NSObjectProtocol, NSRect, NSString};
use objc2_web_kit::WKWebView;

use super::super::controls::rect;
use super::{picker, Delegate, Mode};
use crate::browser_presentation::sidebar_layout::Preview;
use picker::Picker;

impl Delegate {
    pub(in crate::browser_presentation::macos) fn layout(&self, bounds: NSRect) {
        self.layout_with_content(bounds, None);
    }

    pub(in crate::browser_presentation::macos) fn layout_with_content(
        &self,
        bounds: NSRect,
        inline_content: Option<NSRect>,
    ) {
        self.ivars().bounds.set(bounds);
        let (Some(web), Some(toolbar)) = (self.ivars().web.load(), self.toolbar()) else {
            return;
        };
        let chrome_space = toolbar.layout(bounds);
        let space = inline_content.unwrap_or(chrome_space);
        let zoom_supported = web.respondsToSelector(sel!(setPageZoom:));
        let (frame, zoom) = if zoom_supported {
            let (w, h, zoom) = self.ivars().device.get().preview(
                space.size.width,
                space.size.height,
                self.ivars().zoom.get(),
            );
            (
                rect((space.size.width - w) / 2.0, space.size.height - h, w, h),
                zoom,
            )
        } else {
            (space, 1.0)
        };
        // SAFETY: sidebar capability checks that this public WebKit setter
        // exists. Present still works on its previous deployment baseline.
        unsafe {
            if web.frame() != frame {
                web.setFrame(frame);
            }
            if zoom_supported && web.pageZoom() != zoom {
                web.setPageZoom(zoom);
            }
        }
        self.restore_initial_scroll(&web);
        self.sync_sidebar_controls();
    }

    pub(in crate::browser_presentation::macos) fn apply_authored_viewport(&self, preview: Preview) {
        self.ivars().device.set(preview.device);
        self.ivars().zoom.set(preview.zoom);
        // Active scroll and history belong to the guest. The persisted initial
        // scroll is only restored once, on the first page load of a new guest.
    }

    pub(super) fn restore_initial_scroll(&self, web: &WKWebView) {
        let state = self.ivars();
        if !state.page_loaded.get() || self.mode().is_none() {
            return;
        }
        let Some((x, y)) = state
            .initial_scroll
            .take()
            .filter(|(x, y)| x.is_finite() && y.is_finite())
        else {
            return;
        };
        // SAFETY: only finite authored numbers, in the private content world.
        unsafe {
            if web.respondsToSelector(
                sel!(evaluateJavaScript:inFrame:inContentWorld:completionHandler:),
            ) {
                web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(&format!("window.scrollTo({x}, {y})")),
                    None,
                    &picker::world(),
                    None,
                );
            }
        }
    }

    pub(in crate::browser_presentation::macos) fn picker(&self) -> &Picker {
        &self.ivars().picker
    }

    pub(in crate::browser_presentation::macos) fn sync_sidebar_controls(&self) {
        let state = self.ivars();
        if let Some(toolbar) = self.toolbar() {
            toolbar.sync_sidebar(
                state.device.get(),
                state.picker.state(),
                self.page_visible() && !state.capture_busy.get(),
            );
        }
    }

    pub(in crate::browser_presentation::macos) fn clear_pick(&self) -> bool {
        let picker = self.picker();
        if picker.state() == picker::PickState::Idle {
            return false;
        }
        let token = picker.token();
        picker.reset();
        if let Some(web) = self.ivars().web.load() {
            picker::cancel(&web);
        }
        self.sync_sidebar_controls();
        self.send(super::BrowserAction::PickerContextChanged(token));
        true
    }

    pub(super) fn reset_page(&self) {
        self.ivars().page_loaded.set(false);
        self.ivars().capture_busy.set(false);
        self.ivars()
            .page_epoch
            .update(|epoch| epoch.wrapping_add(1));
        // The old world is discarded on a commit. Cancel here too so a
        // blocked or failed provisional navigation cannot leave a picker active.
        self.clear_pick();
        self.sync_sidebar_controls();
    }

    pub(in crate::browser_presentation::macos) fn page_epoch(&self) -> u64 {
        self.ivars().page_epoch.get()
    }

    pub(in crate::browser_presentation::macos) fn capture_web(
        &self,
    ) -> Option<Retained<WKWebView>> {
        self.ivars().web.load().filter(|_| {
            self.mode() == Some(Mode::Sidebar) && self.page_visible() && self.accepting_navigation()
        })
    }
}
