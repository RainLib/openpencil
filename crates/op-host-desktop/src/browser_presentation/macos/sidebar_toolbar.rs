//! A single native strip for the live sidebar. Present has separate controls.

use std::cell::Cell;

use objc2::{rc::Retained, sel};
use objc2_app_kit::{NSControl, NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use super::{
    bind,
    browser_notice::Notice,
    chrome_button::{ChromeButton, Treatment},
    chrome_icons::Icon,
    chrome_widgets::{dark, PaintView, LINE, PILL, STRIP},
    feedback_surface::Feedback,
    rect,
    sidebar_trail::SidebarTrail,
    start_surface::StartSurface,
    toolbar_layout::{Span, ToolbarLayout, CONTROL_H, CONTROL_Y, HEIGHT},
    Delegate, Device, PickState, RecentPage, Surface,
};

pub(super) struct SidebarToolbar {
    strip: Retained<PaintView>,
    pub(super) trail: SidebarTrail,
    pill: Retained<PaintView>,
    divider: Retained<PaintView>,
    pick: Retained<ChromeButton>,
    pub(super) back: Retained<ChromeButton>,
    pub(super) forward: Retained<ChromeButton>,
    pub(super) reload: Retained<ChromeButton>,
    history: Retained<ChromeButton>,
    device: Retained<ChromeButton>,
    import: Retained<ChromeButton>,
    screenshot: Retained<ChromeButton>,
    expand: Retained<ChromeButton>,
    more: Retained<ChromeButton>,
    close: Retained<ChromeButton>,
    expanded: Cell<bool>,
    labeled_import: Cell<bool>,
    capture_state: Cell<Option<(Device, PickState, bool)>>,
    start: StartSurface,
    feedback: Feedback,
    notice: Notice,
}

impl SidebarToolbar {
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        let plain = |icon, label| ChromeButton::new(mtm, Some(icon), "", label, Treatment::Plain);
        Self {
            strip: PaintView::new(mtm, STRIP, 0.0),
            trail: SidebarTrail::new(mtm),
            pill: PaintView::new(mtm, PILL, 14.0),
            divider: PaintView::new(mtm, LINE, 0.0),
            pick: plain(Icon::Pick, "Select a web element"),
            back: plain(Icon::Back, "Back"),
            forward: plain(Icon::Forward, "Forward"),
            reload: plain(Icon::Reload, "Reload"),
            history: plain(Icon::History, "Session history"),
            device: ChromeButton::new(
                mtm,
                Some(Icon::Desktop),
                "",
                "Desktop preview. Change device",
                Treatment::Device,
            ),
            import: ChromeButton::new(
                mtm,
                Some(Icon::Import),
                "",
                "Import as editable layers",
                Treatment::Import,
            ),
            screenshot: plain(Icon::Camera, "Screenshot"),
            expand: plain(Icon::Expand, "Expand Browser"),
            more: plain(Icon::More, "More Browser actions"),
            close: plain(Icon::Split, "Close Browser split"),
            expanded: Cell::new(false),
            labeled_import: Cell::new(false),
            capture_state: Cell::new(None),
            start: StartSurface::new(mtm),
            feedback: Feedback::new(mtm),
            notice: Notice::new(mtm),
        }
    }

    pub(super) fn attach(&self, panel: &NSView, address: &NSTextField, target: &Delegate) {
        // SAFETY: chrome and start are siblings of the WebView. The panel
        // itself paints the backdrop so no opaque sibling can cover WebKit.
        unsafe {
            dark(&self.strip);
            panel.addSubview(&self.start.scroll);
            panel.addSubview(&self.feedback.view);
            panel.addSubview(&self.notice.view);
            panel.addSubview(&self.strip);
            panel.addSubview(&self.trail.view);
            self.strip.addSubview(&self.pick);
            self.strip.addSubview(&self.back);
            self.strip.addSubview(&self.forward);
            self.strip.addSubview(&self.reload);
            self.strip.addSubview(&self.pill);
            self.pill.addSubview(&self.history);
            self.pill.addSubview(address);
            self.pill.addSubview(&self.device);
            self.strip.addSubview(&self.import);
            self.strip.addSubview(&self.screenshot);
            self.strip.addSubview(&self.divider);
            self.strip.addSubview(&self.expand);
            self.strip.addSubview(&self.more);
            self.strip.addSubview(&self.close);
        }
        self.target(Some(target));
    }

    pub(super) fn target(&self, target: Option<&Delegate>) {
        for (control, selector) in [
            (&*self.pick as &NSControl, sel!(pickBrowserElement:)),
            (&*self.history, sel!(showBrowserHistory:)),
            (&*self.device, sel!(changeBrowserDevice:)),
            (&*self.import, sel!(reproduceBrowser:)),
            (&*self.screenshot, sel!(showBrowserCaptureScopes:)),
            (&*self.expand, sel!(toggleBrowserExpanded:)),
            (&*self.more, sel!(showBrowserMore:)),
            (&*self.close, sel!(closeBrowser:)),
        ] {
            bind(control, target, selector);
        }
        self.trail.target(target);
        self.start.target(target);
        self.feedback.target(target);
        self.notice.target(target);
    }

    pub(super) fn layout(&self, bounds: NSRect, address: &NSTextField) -> NSRect {
        let (width, height) = (bounds.size.width, bounds.size.height);
        let layout = ToolbarLayout::new(width);
        let top = (height - HEIGHT).max(0.0);
        let space = self.trail.layout(width, top);
        let frame = |s: Span| rect(s.x, CONTROL_Y, s.w, CONTROL_H);
        let inset_frame = |s: Span| rect(s.x, 0.0, s.w, CONTROL_H);
        // SAFETY: the layout describes disjoint local rectangles. The two
        // accessory buttons are children of the pill, not the text field.
        unsafe {
            self.strip.setFrame(rect(0.0, top, width, HEIGHT));
            self.pick.setFrame(frame(layout.pick));
            for (i, button) in [&self.back, &self.forward, &self.reload]
                .into_iter()
                .enumerate()
            {
                button.setHidden(layout.navigation.is_none());
                if let Some(navigation) = layout.navigation {
                    button.setFrame(frame(navigation[i]));
                }
            }
            self.pill.setFrame(frame(layout.address));
            self.history.setFrame(inset_frame(layout.history));
            self.device.setFrame(inset_frame(layout.device));
            address.setFrame(rect(layout.field.x, 5.0, layout.field.w, 18.0));
            if self.labeled_import.replace(layout.show_import_label) != layout.show_import_label {
                self.import
                    .setTitle(&NSString::from_str(if layout.show_import_label {
                        "Import"
                    } else {
                        ""
                    }));
            }
            self.import.setFrame(frame(layout.import));
            self.screenshot.setFrame(frame(layout.screenshot));
            self.divider.setFrame(rect(
                layout.divider.x,
                CONTROL_Y + 6.0,
                layout.divider.w,
                16.0,
            ));
            self.expand.setFrame(frame(layout.expand));
            self.more.setFrame(frame(layout.more));
            self.close.setFrame(frame(layout.close));
        }
        self.start.layout(space);
        self.feedback.layout(space);
        self.notice.layout(space);
        space
    }

    pub(super) fn set_expanded(&self, expanded: bool) {
        if self.expanded.replace(expanded) == expanded {
            return;
        }
        self.expand.set_icon(
            if expanded {
                Icon::Collapse
            } else {
                Icon::Expand
            },
            false,
        );
        self.expand.label(if expanded {
            "Restore Browser split"
        } else {
            "Expand Browser"
        });
    }

    pub(super) fn history_enabled(&self, enabled: bool) {
        self.history.setEnabled(enabled);
    }

    pub(super) fn sync(&self, device: Device, pick: PickState, ready: bool) {
        let state = Some((device, pick, ready));
        if self.capture_state.replace(state) == state {
            return;
        }
        let icon = match device {
            Device::Responsive => Icon::Desktop,
            Device::Phone => Icon::Phone,
            Device::Tablet => Icon::Tablet,
        };
        self.device.set_icon(icon, false);
        self.device
            .label(&format!("{} preview. Change device", device.label()));
        let (label, icon) = match pick {
            PickState::Idle => ("Select an element in the page", Icon::Pick),
            PickState::Selecting => ("Stop selecting an element", Icon::Pick),
            PickState::Selected => ("Stop selecting an element", Icon::Pick),
        };
        self.pick.set_icon(icon, pick != PickState::Idle);
        self.pick.label(label);
        let selected = pick == PickState::Selected;
        self.import.label(if selected {
            "Import the selection as nodes (Enter)"
        } else {
            "Import page as editable layers"
        });
        self.screenshot.label(if selected {
            "Screenshot the selection onto the canvas (Cmd+Enter)"
        } else {
            "Screenshot"
        });
        self.pick.setEnabled(ready || pick != PickState::Idle);
        self.import
            .setEnabled(ready && pick != PickState::Selecting);
        self.screenshot
            .setEnabled(ready && pick != PickState::Selecting);
    }

    pub(super) fn show(
        &self,
        surface: Surface<'_>,
        recent: &[RecentPage],
        can_enter: bool,
        status: (&str, bool),
        capture_busy: bool,
    ) {
        let start = matches!(surface, Surface::Start);
        self.start.scroll.setHidden(!start);
        if start {
            self.start.sync(recent, can_enter);
        }
        let stage =
            (capture_busy && matches!(surface, Surface::Page)).then_some(if status.0.is_empty() {
                "Processing webpage…"
            } else {
                status.0
            });
        self.feedback.show(surface, can_enter, stage);
        let (text, warning) = if start || matches!(surface, Surface::Page | Surface::Failed(_)) {
            status
        } else {
            ("", false)
        };
        self.notice
            .show(if stage.is_some() { "" } else { text }, warning);
    }
}
