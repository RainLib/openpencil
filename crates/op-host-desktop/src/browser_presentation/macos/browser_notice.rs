//! Native status for Browser actions, with a persistent processing state.

use std::cell::Cell;

use objc2::{rc::Retained, sel};
use objc2_app_kit::{NSProgressIndicator, NSProgressIndicatorStyle, NSTextField};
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
    spinner: Retained<NSProgressIndicator>,
    busy: Cell<bool>,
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
        let spinner = unsafe {
            dark(&view);
            let spinner = NSProgressIndicator::initWithFrame(mtm.alloc(), NSRect::ZERO);
            spinner.setStyle(NSProgressIndicatorStyle::Spinning);
            spinner.setIndeterminate(true);
            spinner.setDisplayedWhenStopped(false);
            view.addSubview(&label);
            view.addSubview(&dismiss);
            view.addSubview(&spinner);
            spinner
        };
        view.setHidden(true);
        Self {
            view,
            label,
            dismiss,
            spinner,
            busy: Cell::new(false),
        }
    }

    pub(super) fn target(&self, target: Option<&Delegate>) {
        bind(&self.dismiss, target, sel!(dismissBrowserNotice:));
    }

    pub(super) fn show(&self, text: &str, warning: bool, busy: bool) {
        let text = if busy && text.is_empty() {
            "Processing webpage…"
        } else {
            text
        };
        // SAFETY: updates do not change the web view's geometry or focus.
        unsafe {
            self.label.setStringValue(&NSString::from_str(text));
            self.label
                .setTextColor(Some(&color(if warning { WARNING } else { TEXT })));
            if self.busy.replace(busy) != busy {
                self.dismiss.setHidden(busy);
                if busy {
                    self.spinner.startAnimation(None)
                } else {
                    self.spinner.stopAnimation(None)
                }
                self.layout_content(self.view.bounds());
            }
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
        let left = if self.busy.get() { 36.0 } else { 11.0 };
        let right = if self.busy.get() { 11.0 } else { 34.0 };
        // SAFETY: these coordinates belong to the notice and its children.
        unsafe {
            self.label.setFrame(rect(
                left,
                5.0,
                (w - left - right).max(0.0),
                (h - 10.0).max(0.0),
            ));
            self.dismiss
                .setFrame(rect((w - 28.0).max(0.0), 10.0, 24.0, 24.0));
            self.spinner
                .setFrame(rect(11.0, ((h - 16.0) / 2.0).max(0.0), 16.0, 16.0));
        }
    }
}
