//! Inline Browser chrome stays screen-sized even when the page is scaled.

use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{NSAccessibility, NSButton, NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use super::{bind, button, rect, Delegate};

pub(super) struct CanvasToolbar {
    exit: Retained<NSButton>,
    pub(super) status: Retained<NSTextField>,
}

impl CanvasToolbar {
    pub(super) fn new(mtm: MainThreadMarker, status: Retained<NSTextField>) -> Self {
        let exit = button(mtm, "×");
        let label = NSString::from_str("Exit Browser preview (Esc)");
        // SAFETY: these controls and their text are owned by the main thread.
        unsafe {
            exit.setAccessibilityLabel(Some(&label));
            exit.setToolTip(Some(&label));
            status.setDrawsBackground(true);
            status.setBackgroundColor(Some(&objc2_app_kit::NSColor::controlBackgroundColor()));
        }
        Self { exit, status }
    }

    pub(super) fn layout(&self, bounds: NSRect) {
        let (w, h) = (bounds.size.width, bounds.size.height);
        // SAFETY: frames are in the clip view's unscaled logical points.
        unsafe {
            self.exit
                .setFrame(rect((w - 31.0).max(0.0), h - 29.0, 27.0, 26.0));
            self.status
                .setFrame(rect(6.0, h - 25.0, (w - 43.0).max(0.0), 19.0));
        }
    }

    pub(super) fn attach(&self, panel: &NSView, target: &Delegate) {
        bind(&self.exit, Some(target), sel!(closeBrowser:));
        // SAFETY: owned views are attached to the retained clip panel.
        unsafe {
            panel.addSubview(&self.status);
            panel.addSubview(&self.exit);
        }
    }

    pub(super) fn detach(&self) {
        bind(&self.exit, None, sel!(closeBrowser:));
    }
}
