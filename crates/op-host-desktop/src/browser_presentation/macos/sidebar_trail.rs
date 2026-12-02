//! Native ancestry controls below the address strip and outside the inspected page.

use std::cell::{Cell, RefCell};

use objc2::{rc::Retained, sel};
use objc2_app_kit::{NSScrollView, NSTextField};
use objc2_foundation::{MainThreadMarker, NSRect};

use super::{
    bind,
    chrome_button::{ChromeButton, Treatment},
    chrome_icons::Icon,
    chrome_widgets::{label, PaintView, MUTED, STRIP},
    rect, Delegate,
};
use crate::browser_presentation::macos::picker::context::Trail;

const HEIGHT: f64 = 29.0;

pub(super) struct SidebarTrail {
    pub(super) view: Retained<PaintView>,
    document: Retained<PaintView>,
    scroll: Retained<NSScrollView>,
    more: Retained<ChromeButton>,
    revision: Cell<Option<(u64, u64)>>,
    buttons: RefCell<Vec<Retained<ChromeButton>>>,
    separators: RefCell<Vec<Retained<NSTextField>>>,
    active: Cell<NSRect>,
    content_width: Cell<f64>,
    reveal: Cell<bool>,
    mtm: MainThreadMarker,
}

impl SidebarTrail {
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        let view = PaintView::new(mtm, STRIP, 0.0);
        let document = PaintView::new(mtm, STRIP, 0.0);
        let more = ChromeButton::new(
            mtm,
            Some(Icon::More),
            "",
            "Toggle box model",
            Treatment::Plain,
        );
        // SAFETY: these are our own main-thread AppKit views. Only the ancestry scrolls.
        let scroll = unsafe {
            let scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
            scroll.setDrawsBackground(false);
            scroll.setDocumentView(Some(&document));
            more.setTag(-1);
            view.addSubview(&scroll);
            view.addSubview(&more);
            view.setHidden(true);
            scroll
        };
        Self {
            view,
            document,
            scroll,
            more,
            mtm,
            revision: Cell::default(),
            buttons: RefCell::default(),
            separators: RefCell::default(),
            active: Cell::new(NSRect::ZERO),
            content_width: Cell::new(0.0),
            reveal: Cell::new(false),
        }
    }

    pub(super) fn target(&self, target: Option<&Delegate>) {
        bind(&self.more, target, sel!(selectBrowserAncestor:));
        for button in self.buttons.borrow().iter() {
            bind(button, target, sel!(selectBrowserAncestor:));
        }
    }

    pub(super) fn update(&self, target: &Delegate, trail: Option<(u64, u64, &Trail)>) -> bool {
        let revision = trail.map(|(generation, revision, _)| (generation, revision));
        if self.revision.replace(revision) == revision {
            return false;
        }
        // SAFETY: the old controls are ours and their non-owning target is cleared before removal.
        unsafe {
            for button in self.buttons.borrow_mut().drain(..) {
                bind(&button, None, sel!(selectBrowserAncestor:));
                button.removeFromSuperview();
            }
            for separator in self.separators.borrow_mut().drain(..) {
                separator.removeFromSuperview();
            }
        }
        self.view.setHidden(trail.is_none());
        let Some((_, _, trail)) = trail else {
            return true;
        };
        let mut x = 0.0;
        for (index, name) in trail.labels.iter().enumerate() {
            if index > 0 {
                let chevron = label(self.mtm, "›", 12.0, false, MUTED, false, true);
                unsafe {
                    chevron.setFrame(rect(x, 5.0, 9.0, 19.0));
                    self.document.addSubview(&chevron);
                }
                self.separators.borrow_mut().push(chevron);
                x += 9.0;
            }
            let current = index == trail.active;
            let tooltip = if current { &trail.detail } else { name };
            let button =
                ChromeButton::new(self.mtm, None, name, tooltip, Treatment::Crumb(current));
            let width = button.crumb_width();
            let frame = rect(x, 5.0, width, 20.0);
            unsafe {
                button.setTag(index as isize);
                button.setFrame(frame);
                self.document.addSubview(&button);
            }
            bind(&button, Some(target), sel!(selectBrowserAncestor:));
            self.buttons.borrow_mut().push(button);
            if current {
                self.active.set(frame);
            }
            x += width;
        }
        self.content_width.set(x);
        self.reveal.set(true);
        true
    }

    pub(super) fn layout(&self, width: f64, top: f64) -> NSRect {
        let (page, row) = viewport(width, top, self.revision.get().is_some());
        if row.size.height == 0.0 {
            return page;
        }
        let scroll = rect(12.0, 0.0, (width - 46.0).max(0.0), row.size.height);
        let resized = self.scroll.frame().size.width != scroll.size.width;
        unsafe {
            self.view.setFrame(row);
            self.scroll.setFrame(scroll);
            self.document.setFrame(rect(
                0.0,
                0.0,
                self.content_width.get().max(scroll.size.width),
                row.size.height,
            ));
            self.more
                .setFrame(rect((width - 30.0).max(0.0), 3.0, 24.0, 24.0));
            if self.reveal.replace(false) || resized {
                self.document.scrollRectToVisible(self.active.get());
            }
        }
        page
    }
}

fn viewport(width: f64, top: f64, selected: bool) -> (NSRect, NSRect) {
    let height = if selected {
        top.clamp(0.0, HEIGHT)
    } else {
        0.0
    };
    let page = rect(0.0, 0.0, width, top - height);
    (page, rect(0.0, page.size.height, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser_presentation::macos::controls::toolbar_layout;

    #[test]
    fn browser_ancestry_reserves_an_independent_row_and_restores_the_page() {
        for width in [320.0, 480.0, 1440.0] {
            let top = 700.0 - toolbar_layout::HEIGHT;
            let (idle, hidden) = viewport(width, top, false);
            let (picked, row) = viewport(width, top, true);
            assert_eq!(hidden.size.height, 0.0);
            assert_eq!(row, rect(0.0, 635.0, width, 29.0));
            assert_eq!(picked.size.height, row.origin.y);
            assert_eq!(picked.size.width, width);
            assert_eq!(row.origin.y + row.size.height, idle.size.height);
            assert_eq!(viewport(width, top, false).0, idle);
        }
    }
}
