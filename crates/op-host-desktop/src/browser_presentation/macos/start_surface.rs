//! Scrollable Browser start surface and session-only recent affordances.

use std::cell::Cell;

use objc2::{rc::Retained, sel};
use objc2_app_kit::{NSScrollView, NSTextField};
use objc2_foundation::{MainThreadMarker, NSRect, NSSize, NSString};

use super::{
    bind,
    chrome_button::{enter_button, ChromeButton, Treatment},
    chrome_icons::Icon,
    chrome_widgets::{color, dark, label, mark, Paint, PaintView, LINE, MUTED, PAGE, STRIP, TEXT},
    rect, Delegate, RecentPage, MAX_RECENT,
};

struct Affordance {
    mark: Retained<PaintView>,
    title: Retained<NSTextField>,
    description: Retained<NSTextField>,
}

pub(super) struct StartSurface {
    pub(super) scroll: Retained<NSScrollView>,
    content: Retained<PaintView>,
    globe: Retained<PaintView>,
    title: Retained<NSTextField>,
    intro: Retained<NSTextField>,
    enter: Retained<ChromeButton>,
    rule: Retained<PaintView>,
    ways: Retained<NSTextField>,
    affordances: [Affordance; 3],
    recent_title: Retained<NSTextField>,
    suggestion: Retained<NSTextField>,
    recent: [Retained<ChromeButton>; MAX_RECENT],
    count: Cell<usize>,
}

impl StartSurface {
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        let content = PaintView::make(
            mtm,
            Paint {
                fill: PAGE,
                radius: 0.0,
                flipped: true,
                glyph: None,
            },
        );
        let globe = mark(mtm, Icon::Globe, 27.0, STRIP, 24.0, TEXT);
        let title = label(mtm, "Import a website", 20.0, true, TEXT, false, true);
        let intro = label(mtm, "Browse a website and bring all or part of it onto your canvas as editable layers or an image.",
            13.0, false, MUTED, true, true);
        let enter = enter_button(mtm);
        let rule = PaintView::new(mtm, LINE, 0.0);
        let ways = label(mtm, "Ways to import", 13.0, true, TEXT, false, false);
        let affordances = [
            (
                Icon::Import,
                "Import a page",
                "Recreate the current page as editable design layers.",
            ),
            (
                Icon::Pick,
                "Import an element",
                "Pick a part of the page to import only that element.",
            ),
            (
                Icon::Camera,
                "Take a screenshot",
                "Capture the full page, visible area, or selected element as an image.",
            ),
        ]
        .map(|(icon, title, description)| Affordance {
            mark: mark(mtm, icon, 14.0, STRIP, 7.0, TEXT),
            title: label(mtm, title, 12.0, true, TEXT, false, false),
            description: label(mtm, description, 12.0, false, MUTED, true, false),
        });
        let recent_title = label(mtm, "Suggested", 13.0, true, TEXT, false, false);
        let suggestion = label(
            mtm,
            "Pages you visit in this Browser session will appear here.",
            12.0,
            false,
            MUTED,
            true,
            false,
        );
        let recent = std::array::from_fn(|i| {
            let row = ChromeButton::new(mtm, Some(Icon::Globe), "", "", Treatment::Row);
            // SAFETY: a stable slot in this start page's live, bounded list.
            unsafe { row.setTag(i as isize) };
            row.setHidden(true);
            row
        });
        // SAFETY: the clip view owns the flipped, locally painted document.
        let scroll = unsafe {
            let scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
            dark(&scroll);
            scroll.setHasVerticalScroller(true);
            scroll.setAutohidesScrollers(true);
            scroll.setBackgroundColor(&color(PAGE));
            scroll.setDocumentView(Some(&content));
            content.addSubview(&globe);
            content.addSubview(&title);
            content.addSubview(&intro);
            content.addSubview(&enter);
            content.addSubview(&rule);
            content.addSubview(&ways);
            for details in &affordances {
                content.addSubview(&details.mark);
                content.addSubview(&details.title);
                content.addSubview(&details.description);
            }
            content.addSubview(&recent_title);
            content.addSubview(&suggestion);
            for entry in &recent {
                content.addSubview(entry);
            }
            scroll
        };
        Self {
            scroll,
            content,
            globe,
            title,
            intro,
            enter,
            rule,
            ways,
            affordances,
            recent_title,
            suggestion,
            recent,
            count: Cell::new(0),
        }
    }

    pub(super) fn target(&self, target: Option<&Delegate>) {
        bind(&self.enter, target, sel!(focusBrowserAddress:));
        for button in &self.recent {
            bind(button, target, sel!(openBrowserRecent:));
        }
    }

    pub(super) fn sync(&self, entries: &[RecentPage], can_enter: bool) {
        let count = entries.len().min(self.recent.len());
        self.count.set(count);
        // SAFETY: entry labels are plain native text, never HTML or menu syntax.
        unsafe {
            self.enter.setEnabled(can_enter);
            self.recent_title
                .setStringValue(&NSString::from_str(if count == 0 {
                    "Suggested"
                } else {
                    "Recent"
                }));
            self.suggestion.setHidden(count != 0);
            for (i, button) in self.recent.iter().enumerate() {
                let entry = entries.get(i);
                if let Some(entry) = entry {
                    let url = NSString::from_str(entry.url.as_str());
                    button.setTitle(&NSString::from_str(&entry.title));
                    button.label(&format!("Open {}", entry.title));
                    button.setToolTip(Some(&url));
                }
                button.setHidden(entry.is_none());
            }
        }
        self.layout(self.scroll.frame());
    }

    pub(super) fn layout(&self, frame: NSRect) {
        // SAFETY: flip the scroll document, not the surrounding AppKit panel.
        unsafe {
            self.scroll.setFrame(frame);
            let viewport = self.scroll.contentSize();
            let width = viewport.width.max(0.0);
            let height = (566.0_f64 + self.count.get() as f64 * 33.0).max(viewport.height);
            self.content.setFrameSize(NSSize::new(width, height));
            let column = (width - 48.0).clamp(0.0, 396.0);
            let left = ((width - column) / 2.0).floor();
            let center = width / 2.0;
            self.globe.setFrame(rect(center - 24.0, 60.0, 48.0, 48.0));
            self.title.setFrame(rect(left, 122.0, column, 28.0));
            self.intro.setFrame(rect(left, 156.0, column, 44.0));
            self.enter.setFrame(rect(center - 62.0, 214.0, 124.0, 32.0));
            self.rule.setFrame(rect(left, 271.0, column, 1.0));
            self.ways.setFrame(rect(left, 290.0, column, 20.0));
            for (i, row) in self.affordances.iter().enumerate() {
                let top = 323.0 + i as f64 * 58.0;
                row.mark.setFrame(rect(left, top, 28.0, 28.0));
                row.title
                    .setFrame(rect(left + 38.0, top - 1.0, (column - 38.0).max(0.0), 17.0));
                row.description.setFrame(rect(
                    left + 38.0,
                    top + 17.0,
                    (column - 38.0).max(0.0),
                    34.0,
                ));
            }
            self.recent_title.setFrame(rect(left, 504.0, column, 18.0));
            self.suggestion.setFrame(rect(left, 532.0, column, 30.0));
            for (i, row) in self.recent.iter().enumerate() {
                row.setFrame(rect(left, 532.0 + i as f64 * 33.0, column, 29.0));
            }
        }
    }
}
