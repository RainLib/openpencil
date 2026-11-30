//! Dismissible result or validation message above the Browser page.

use objc2::{rc::Retained, sel};
use objc2_app_kit::NSTextField;
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use super::{
    bind,
    chrome_button::{ChromeButton, Treatment},
    chrome_icons::Icon,
    chrome_widgets::{color, dark, label, PaintView, PILL, TEXT, WARNING},
    rect, Delegate,
};

pub(super) struct Notice {
    pub(super) view: Retained<PaintView>,
    label: Retained<NSTextField>,
    dismiss: Retained<ChromeButton>,
}

impl Notice {
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        let view = PaintView::new(mtm, PILL, 8.0);
        let label = label(mtm, "", 12.0, false, TEXT, true, false);
        let dismiss = ChromeButton::new(
            mtm,
            Some(Icon::Dismiss),
            "",
            "Dismiss message",
            Treatment::Plain,
        );
        // SAFETY: this small banner is a sibling above, not part of, the web page.
        unsafe {
            dark(&view);
            view.addSubview(&label);
            view.addSubview(&dismiss);
        }
        view.setHidden(true);
        Self {
            view,
            label,
            dismiss,
        }
    }

    pub(super) fn target(&self, target: Option<&Delegate>) {
        bind(&self.dismiss, target, sel!(dismissBrowserNotice:));
    }

    pub(super) fn show(&self, text: &str, warning: bool) {
        // SAFETY: updates do not change the web view's geometry or focus.
        unsafe {
            self.label.setStringValue(&NSString::from_str(text));
            self.label
                .setTextColor(Some(&color(if warning { WARNING } else { TEXT })));
        }
        self.view.setHidden(text.is_empty());
    }

    pub(super) fn layout(&self, space: NSRect) {
        let w = (space.size.width - 28.0).clamp(0.0, 450.0);
        let x = ((space.size.width - w) / 2.0).floor();
        const H: f64 = 44.0;
        // SAFETY: browser-local coordinates in AppKit points.
        unsafe {
            self.view
                .setFrame(rect(x, (space.size.height - H - 8.0).max(0.0), w, H));
        }
        self.layout_content(self.view.bounds());
    }

    fn layout_content(&self, bounds: NSRect) {
        let (w, h) = (bounds.size.width, bounds.size.height);
        // SAFETY: these coordinates belong to the notice and its children.
        unsafe {
            self.label
                .setFrame(rect(11.0, 5.0, (w - 45.0).max(0.0), (h - 10.0).max(0.0)));
            self.dismiss
                .setFrame(rect((w - 28.0).max(0.0), 10.0, 24.0, 24.0));
        }
    }
}
