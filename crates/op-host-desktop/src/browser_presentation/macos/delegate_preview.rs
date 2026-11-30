//! Native viewport settings and generation-bound capture readiness.

use objc2::{rc::Retained, sel, DeclaredClass};
use objc2_foundation::{NSObjectProtocol, NSRect, NSString};
use objc2_web_kit::WKWebView;

use super::super::controls::rect;
use super::{picker, Delegate, Mode};
use picker::Picker;

impl Delegate {
    pub(in crate::browser_presentation::macos) fn layout(&self, bounds: NSRect) {
        self.ivars().bounds.set(bounds);
        let (Some(web), Some(toolbar)) = (self.ivars().web.load(), self.toolbar()) else {
            return;
        };
        let space = toolbar.layout(bounds);
        let (frame, zoom) = if self.mode() == Some(Mode::Sidebar) {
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
            if web.respondsToSelector(sel!(setPageZoom:)) && web.pageZoom() != zoom {
                web.setPageZoom(zoom);
            }
        }
        self.restore_initial_scroll(&web);
        self.sync_sidebar_controls();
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
            let pick = state.picker.state();
            toolbar.sync_sidebar(
                state.device.get().label(),
                state.zoom.get(),
                match pick {
                    picker::PickState::Idle => "Select",
                    picker::PickState::Selecting => "Cancel",
                    picker::PickState::Selected => "Clear",
                },
                state.page_loaded.get(),
                pick == picker::PickState::Selected,
            );
        }
    }

    pub(in crate::browser_presentation::macos) fn clear_pick(&self) -> bool {
        let picker = self.picker();
        if picker.state() == picker::PickState::Idle {
            return false;
        }
        picker.reset();
        if let Some(web) = self.ivars().web.load() {
            picker::cancel(&web);
        }
        self.sync_sidebar_controls();
        true
    }

    pub(super) fn reset_page(&self) {
        self.ivars().page_loaded.set(false);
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
            self.mode() == Some(Mode::Sidebar)
                && self.ivars().page_loaded.get()
                && self.accepting_navigation()
        })
    }
}
