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
        self.layout_with_content(bounds, self.ivars().inline_layout.get());
    }

    pub(in crate::browser_presentation::macos) fn layout_with_content(
        &self,
        bounds: NSRect,
        inline: Option<(NSRect, NSRect, bool)>,
    ) {
        self.ivars().bounds.set(bounds);
        self.ivars().inline_layout.set(inline);
        let (Some(web), Some(toolbar)) = (self.ivars().web.load(), self.toolbar()) else {
            return;
        };
        let space = toolbar.layout(bounds, inline);
        let zoom_supported = web.respondsToSelector(sel!(setPageZoom:));
        let (frame, zoom) = if zoom_supported && inline.is_some() {
            // The layer already received its initial device size from the
            // authoring command. Direct resizing changes the live CSS viewport.
            (space, self.ivars().zoom.get())
        } else if zoom_supported {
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
            toolbar.sync_preview(
                state.device.get(),
                state.zoom.get(),
                state.picker.state(),
                self.capture_web().is_some() && !state.capture_busy.get(),
            );
            if state.picker.sync_trail(&toolbar, self) {
                self.layout(state.bounds.get());
            }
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
            picker::cancel(&web, token);
        }
        self.sync_sidebar_controls();
        self.send(super::BrowserAction::PickerContextChanged(token));
        true
    }

    pub(in crate::browser_presentation::macos) fn leave_canvas_pick(&self) {
        // A stale guest overlay may outlive the host's Idle transition (for
        // example, navigation or a capture lease finishing mid-handoff).
        if !self.clear_pick() {
            if let Some(web) = self.ivars().web.load() {
                picker::cancel(&web, self.picker().token());
            }
        }
    }

    pub(super) fn reset_page(&self) {
        self.ivars().page_loaded.set(false);
        self.ivars().capture_busy.set(false);
        self.ivars()
            .page_epoch
            .update(|epoch| epoch.wrapping_add(1));
        // The old world is discarded on a commit. Cancel here too so a
        // blocked or failed provisional navigation cannot leave a picker active.
        self.leave_canvas_pick();
        self.sync_sidebar_controls();
    }

    pub(in crate::browser_presentation::macos) fn page_epoch(&self) -> u64 {
        self.ivars().page_epoch.get()
    }

    pub(in crate::browser_presentation::macos) fn capture_web(
        &self,
    ) -> Option<Retained<WKWebView>> {
        self.ivars().web.load().filter(|web| {
            let can_capture = self.mode() == Some(Mode::Sidebar)
                || (self.mode() == Some(Mode::Canvas)
                    && self
                        .ivars()
                        .inline_layout
                        .get()
                        .is_some_and(|(_, _, live)| live)
                    && super::super::capture_supported(web));
            can_capture && self.page_visible() && self.accepting_navigation()
        })
    }
}
