//! Feedback that occupies the Browser viewport during loading or failure.

use std::cell::Cell;

use objc2::{rc::Retained, sel};
use objc2_app_kit::{NSProgressIndicator, NSProgressIndicatorStyle, NSTextField};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use super::{
    bind,
    chrome_button::{enter_button, ChromeButton},
    chrome_icons::Icon,
    chrome_widgets::{dark, label, mark, PaintView, MUTED, PAGE, STRIP, TEXT, WARNING},
    rect, Delegate, Surface,
};

pub(super) struct Feedback {
    pub(super) view: Retained<PaintView>,
    spinner: Retained<NSProgressIndicator>,
    error: Retained<PaintView>,
    title: Retained<NSTextField>,
    detail: Retained<NSTextField>,
    enter: Retained<ChromeButton>,
    animating: Cell<bool>,
}

impl Feedback {
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        let view = PaintView::new(mtm, PAGE, 0.0);
        let error = mark(mtm, Icon::Warning, 21.0, STRIP, 18.0, WARNING);
        let title = label(mtm, "", 17.0, true, TEXT, false, true);
        let detail = label(mtm, "", 13.0, false, MUTED, true, true);
        let enter = enter_button(mtm);
        // SAFETY: AppKit owns the indeterminate indicator and its animation.
        let spinner = unsafe {
            dark(&view);
            let spinner = NSProgressIndicator::initWithFrame(mtm.alloc(), NSRect::ZERO);
            spinner.setStyle(NSProgressIndicatorStyle::Spinning);
            spinner.setIndeterminate(true);
            spinner.setDisplayedWhenStopped(false);
            view.addSubview(&spinner);
            view.addSubview(&error);
            view.addSubview(&title);
            view.addSubview(&detail);
            view.addSubview(&enter);
            spinner
        };
        Self {
            view,
            spinner,
            error,
            title,
            detail,
            enter,
            animating: Cell::new(false),
        }
    }

    pub(super) fn target(&self, target: Option<&Delegate>) {
        bind(&self.enter, target, sel!(focusBrowserAddress:));
    }

    pub(super) fn show(&self, surface: Surface<'_>, can_enter: bool, capture_stage: Option<&str>) {
        let (title, detail, loading, failure) = match (surface, capture_stage) {
            (Surface::Page, Some(stage)) => (
                if stage.starts_with("Capturing screenshot") {
                    "Capturing screenshot"
                } else {
                    "Importing from the web"
                },
                stage,
                true,
                false,
            ),
            (Surface::Preparing, _) => ("Preparing Browser…", "", true, false),
            (Surface::Loading, _) => ("Loading page…", "", true, false),
            (Surface::Failed(message), _) => ("Page unavailable", message, false, true),
            _ => ("", "", false, false),
        };
        self.view.setHidden(!loading && !failure);
        self.error.setHidden(!failure);
        self.detail.setHidden(detail.is_empty());
        self.enter.setHidden(!failure || !can_enter);
        // SAFETY: these are the retained controls of the current panel.
        unsafe {
            self.title.setStringValue(&NSString::from_str(title));
            self.detail.setStringValue(&NSString::from_str(detail));
            if self.animating.replace(loading) != loading {
                if loading {
                    self.spinner.startAnimation(None);
                } else {
                    self.spinner.stopAnimation(None);
                }
            }
        }
        self.layout(self.view.frame());
    }

    pub(super) fn layout(&self, frame: NSRect) {
        let (w, h) = (frame.size.width, frame.size.height);
        let column = (w - 48.0).clamp(0.0, 384.0);
        let x = ((w - column) / 2.0).floor();
        let middle = (h * 0.54).floor();
        // SAFETY: feedback fills just the page area below the strip.
        unsafe {
            self.view.setFrame(frame);
            self.spinner
                .setFrame(rect(w / 2.0 - 10.0, middle + 30.0, 20.0, 20.0));
            self.error
                .setFrame(rect(w / 2.0 - 18.0, middle + 24.0, 36.0, 36.0));
            self.title.setFrame(rect(x, middle - 8.0, column, 24.0));
            self.detail.setFrame(rect(x, middle - 62.0, column, 46.0));
            self.enter
                .setFrame(rect(w / 2.0 - 62.0, middle - 100.0, 124.0, 32.0));
        }
    }
}
