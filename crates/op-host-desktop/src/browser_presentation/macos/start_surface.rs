//! Scrollable Browser start surface and session-only recent affordances.

use std::cell::Cell;

use objc2::{rc::Retained, sel};
use objc2_app_kit::{NSScrollView, NSTextField};
use objc2_foundation::{MainThreadMarker, NSRect, NSSize, NSString};

use super::{
    bind,
    chrome_button::{enter_button, ChromeButton, Treatment},
    chrome_icons::Icon,
    chrome_widgets::{color, dark, label, mark, Paint, PaintView, MUTED, PAGE},
    rect, Delegate, RecentPage, MAX_RECENT,
};

const HERO_TEXT: u32 = 0xc7c7c9;
const CONTENT_MAX: f64 = 680.0;
const ROW_HEIGHT: f64 = 42.0;
const ROW_STEP: f64 = 48.0;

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
    affordances: [Affordance; 3],
    recent_mark: Retained<PaintView>,
    recent_title: Retained<NSTextField>,
    clear: Retained<ChromeButton>,
    suggestion: Retained<NSTextField>,
    recent: [Retained<ChromeButton>; MAX_RECENT],
    count: Cell<usize>,
}

impl StartSurface {
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        let content = PaintView::make(
            mtm,
            Paint {
                fill: Some(PAGE),
                radius: 0.0,
                flipped: true,
                outline: None,
                glyph: None,
            },
        );
        let globe = mark(mtm, Icon::Globe, 26.0, HERO_TEXT, 16.0, 0x1b1b1d);
        let title = label(
            mtm,
            "Import from the web",
            18.0,
            true,
            HERO_TEXT,
            false,
            true,
        );
        let intro = label(mtm, "Open a live site or your localhost dev server, then bring it onto the canvas as editable layers.",
            16.0, false, MUTED, true, true);
        let enter = enter_button(mtm);
        let affordances = [
            (
                Icon::Import,
                "Import the full page",
                "Reproduce it as frames, text, and images.",
            ),
            (
                Icon::Pick,
                "Import an element",
                "Pick one element instead of the whole page.",
            ),
            (
                Icon::Camera,
                "Import a screenshot",
                "Bring the page onto the canvas as a PNG.",
            ),
        ]
        .map(|(icon, title, description)| Affordance {
            mark: mark(mtm, icon, 20.0, 0x3a3a3d, 8.0, MUTED),
            title: label(mtm, title, 14.0, true, HERO_TEXT, true, true),
            description: label(mtm, description, 14.0, false, MUTED, true, true),
        });
        let recent_mark = mark(mtm, Icon::History, 16.0, PAGE, 0.0, MUTED);
        let recent_title = label(mtm, "Suggested", 14.0, true, HERO_TEXT, false, false);
        let clear = ChromeButton::new(
            mtm,
            None,
            "Clear All",
            "Clear recent Browser pages",
            Treatment::Plain,
        );
        clear.setHidden(true);
        let suggestion = label(
            mtm,
            "Pages you visit in this Browser session will appear here.",
            13.0,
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
            for details in &affordances {
                content.addSubview(&details.mark);
                content.addSubview(&details.title);
                content.addSubview(&details.description);
            }
            content.addSubview(&recent_mark);
            content.addSubview(&recent_title);
            content.addSubview(&clear);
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
            affordances,
            recent_mark,
            recent_title,
            clear,
            suggestion,
            recent,
            count: Cell::new(0),
        }
    }

    pub(super) fn target(&self, target: Option<&Delegate>) {
        bind(&self.enter, target, sel!(focusBrowserAddress:));
        bind(&self.clear, target, sel!(clearBrowserRecent:));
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
            self.clear.setHidden(count == 0);
            for (i, button) in self.recent.iter().enumerate() {
                let entry = entries.get(i);
                if let Some(entry) = entry {
                    let url = NSString::from_str(entry.url.as_str());
                    button.setTitle(&NSString::from_str(
                        entry
                            .url
                            .as_str()
                            .trim_start_matches("https://")
                            .trim_start_matches("http://")
                            .trim_end_matches('/'),
                    ));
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
            let group = (width - 42.0).clamp(0.0, CONTENT_MAX);
            let left = ((width - group) / 2.0).floor();
            let center = width / 2.0;
            let intro_width = group.min(428.0);
            let column = ((group - 28.0) / 3.0).max(0.0);
            let compact = column < 148.0;
            let narrow = width < 380.0;
            let badge_y = if narrow { 342.0 } else { 324.0 };
            let recent_y = badge_y + if compact { 214.0 } else { 150.0 };
            let height =
                (recent_y + 68.0 + self.count.get() as f64 * ROW_STEP).max(viewport.height);
            self.content.setFrameSize(NSSize::new(width, height));
            self.globe.setFrame(rect(center - 28.0, 56.0, 56.0, 56.0));
            self.title.setFrame(rect(left, 132.0, group, 28.0));
            self.intro.setFrame(rect(
                center - intro_width * 0.5,
                164.0,
                intro_width,
                if narrow { 72.0 } else { 56.0 },
            ));
            self.enter.setFrame(rect(
                center - 64.0,
                if narrow { 251.0 } else { 236.0 },
                128.0,
                32.0,
            ));
            for (i, row) in self.affordances.iter().enumerate() {
                let x = left + i as f64 * (column + 14.0);
                let title_height = if compact && (i != 1 || narrow) {
                    42.0
                } else {
                    22.0
                };
                row.mark
                    .setFrame(rect(x + (column - 36.0) / 2.0, badge_y, 36.0, 36.0));
                row.title
                    .setFrame(rect(x, badge_y + 49.0, column, title_height));
                row.description
                    .setFrame(rect(x, badge_y + 55.0 + title_height, column, 96.0));
            }
            self.recent_mark.setFrame(rect(left, recent_y, 18.0, 20.0));
            self.recent_title
                .setFrame(rect(left + 26.0, recent_y, (group - 100.0).max(0.0), 20.0));
            self.clear
                .setFrame(rect(left + group - 58.0, recent_y - 4.0, 58.0, 28.0));
            self.suggestion
                .setFrame(rect(left, recent_y + 33.0, group, 32.0));
            for (i, row) in self.recent.iter().enumerate() {
                row.setFrame(rect(
                    left,
                    recent_y + 33.0 + i as f64 * ROW_STEP,
                    group,
                    ROW_HEIGHT,
                ));
            }
        }
    }
}
