//! Screen-sized Browser chrome. The page clip is independent of these controls.

use objc2::{rc::Retained, runtime::Sel, sel};
use objc2_app_kit::{NSButton, NSControl, NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};
use std::cell::Cell;

use super::{
    bind,
    chrome_button::{ChromeButton, Treatment},
    chrome_icons::Icon,
    chrome_widgets::{self, PaintView},
    rect, Delegate, Device, PickState, Toolbar,
};

pub(super) struct CanvasToolbar {
    strip: Retained<PaintView>,
    more: Retained<ChromeButton>,
    device: Retained<ChromeButton>,
    sidebar: Retained<ChromeButton>,
    present: Retained<ChromeButton>,
    exit: Retained<ChromeButton>,
    pick: Retained<ChromeButton>,
    screenshot: Retained<ChromeButton>,
    import: Retained<ChromeButton>,
    pub(super) status: Retained<NSTextField>,
    pub(super) live: Cell<bool>,
}

pub(super) fn nav_button(mtm: MainThreadMarker, icon: Icon, label: &str) -> Retained<NSButton> {
    Retained::into_super(ChromeButton::new(
        mtm,
        Some(icon),
        "",
        label,
        Treatment::Plain,
    ))
}

impl CanvasToolbar {
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        let icon = |icon, label, kind| ChromeButton::new(mtm, Some(icon), "", label, kind);
        let title = |text, label, kind| ChromeButton::new(mtm, None, text, label, kind);
        Self {
            strip: PaintView::make(
                mtm,
                chrome_widgets::Paint {
                    fill: Some(chrome_widgets::STRIP),
                    radius: 14.0,
                    flipped: false,
                    outline: Some(chrome_widgets::LINE),
                    glyph: None,
                },
            ),
            more: icon(Icon::Grip, "Browser history and zoom", Treatment::Plain),
            device: icon(Icon::Desktop, "Change Browser device", Treatment::Plain),
            sidebar: icon(Icon::Split, "Open in Browser sidebar", Treatment::Plain),
            present: icon(Icon::Open, "Present Browser", Treatment::Plain),
            exit: title("Esc", "Exit Browser preview (Esc)", Treatment::Capsule),
            pick: icon(Icon::Pick, "Pick Browser element", Treatment::CanvasAction),
            screenshot: icon(
                Icon::Camera,
                "Capture Browser screenshot",
                Treatment::CanvasAction,
            ),
            import: title(
                "Import",
                "Import editable Browser content",
                Treatment::CanvasAction,
            ),
            status: chrome_widgets::label(mtm, "", 10.0, false, chrome_widgets::TEXT, false, false),
            live: Cell::new(false),
        }
    }

    pub(super) fn layout(&self, bounds: NSRect, page: NSRect, chrome: &Toolbar, live: bool) {
        self.live.set(live);
        let w = bounds.size.width;
        let strip_y =
            (page.origin.y + page.size.height + 7.0).min((bounds.size.height - 25.0).max(0.0));
        let footer_y = (page.origin.y - 23.0).max(0.0);
        let footer_x = ((w - 106.0) * 0.5).max(0.0);
        // At phone widths the pill is still one row. The secondary actions
        // are removed in importance order before the address and Esc.
        let show_more = w >= 175.0;
        let show_reload = w >= 96.0;
        let show_device = w >= 119.0;
        let show_present = w >= 155.0;
        let show_sidebar = w >= 202.0;
        let reload_x = if show_more { 23.0 } else { 5.0 };
        let left = if show_reload { reload_x + 23.0 } else { 8.0 };
        let present_x = w - 55.0;
        let sidebar_x = w - 76.0;
        let device_x = w - if show_sidebar {
            97.0
        } else if show_present {
            76.0
        } else {
            55.0
        };
        let right = if show_device {
            w - device_x + 2.0
        } else {
            37.0
        };
        // SAFETY: page, strip and footer are unscaled local AppKit points.
        unsafe {
            self.strip.setFrame(rect(0.0, strip_y, w, 25.0));
            self.more.setFrame(rect(4.0, strip_y + 2.0, 19.0, 21.0));
            chrome
                .reload
                .setFrame(rect(reload_x, strip_y + 2.0, 22.0, 21.0));
            chrome
                .address
                .setFrame(rect(left, strip_y + 3.0, (w - left - right).max(1.0), 19.0));
            self.device
                .setFrame(rect(device_x, strip_y + 2.0, 21.0, 21.0));
            self.sidebar
                .setFrame(rect(sidebar_x, strip_y + 2.0, 21.0, 21.0));
            self.present
                .setFrame(rect(present_x, strip_y + 2.0, 21.0, 21.0));
            self.exit
                .setFrame(rect((w - 36.0).max(0.0), strip_y + 3.0, 32.0, 19.0));
            self.pick.setFrame(rect(footer_x, footer_y, 23.0, 20.0));
            self.screenshot
                .setFrame(rect(footer_x + 28.0, footer_y, 23.0, 20.0));
            self.import
                .setFrame(rect(footer_x + 56.0, footer_y, 50.0, 20.0));
            self.status
                .setFrame(rect(5.0, footer_y + 2.0, (footer_x - 9.0).max(0.0), 16.0));
            self.strip.setHidden(!live);
            chrome.address.setHidden(!live || w < 72.0);
            self.more.setHidden(!live || !show_more);
            chrome.reload.setHidden(!live || !show_reload);
            self.device.setHidden(!live || !show_device);
            self.sidebar.setHidden(!live || !show_sidebar);
            self.present.setHidden(!live || !show_present);
            self.exit.setHidden(!live);
            self.pick.setHidden(!live || w < 108.0);
            self.screenshot.setHidden(!live || w < 108.0);
            self.import.setHidden(!live || w < 108.0);
            self.status
                .setHidden(!live || self.status.stringValue().is_empty());
        }
    }

    fn controls(&self) -> [(&NSControl, Sel); 8] {
        [
            (&self.more, sel!(showBrowserMore:)),
            (&self.device, sel!(changeBrowserDevice:)),
            (&self.sidebar, sel!(openBrowserSidebar:)),
            (&self.present, sel!(presentBrowserCanvas:)),
            (&self.exit, sel!(closeBrowser:)),
            (&self.pick, sel!(pickBrowserElement:)),
            (&self.screenshot, sel!(showBrowserCaptureScopes:)),
            (&self.import, sel!(reproduceBrowser:)),
        ]
    }

    pub(super) fn attach(&self, panel: &NSView, chrome: &Toolbar, target: &Delegate) {
        // SAFETY: controls are owned by the retained canvas panel.
        unsafe {
            chrome_widgets::dark(panel);
            panel.addSubview(&self.strip);
            panel.addSubview(&chrome.reload);
            panel.addSubview(&chrome.address);
            for (control, selector) in self.controls() {
                bind(control, Some(target), selector);
                panel.addSubview(control);
            }
            panel.addSubview(&self.status);
        }
    }

    pub(super) fn detach(&self) {
        for (control, selector) in self.controls() {
            bind(control, None, selector);
        }
    }

    pub(super) fn sync(&self, device: Device, _: f64, pick: PickState, ready: bool) {
        let icon = match device {
            Device::Responsive => Icon::Desktop,
            Device::Phone => Icon::Phone,
            Device::Tablet => Icon::Tablet,
        };
        self.device.set_icon(icon, false);
        self.pick.set_icon(Icon::Pick, pick != PickState::Idle);
        // SAFETY: these controls are mutated only on the main thread.
        unsafe {
            self.pick.setEnabled(ready || pick == PickState::Selecting);
            self.screenshot
                .setEnabled(ready && pick != PickState::Selecting);
            self.import
                .setEnabled(ready && pick != PickState::Selecting);
            let label = if pick == PickState::Selected {
                "Import a"
            } else {
                "Import"
            };
            let label = NSString::from_str(label);
            if self.import.title() != label {
                self.import.setTitle(&label);
            }
        }
    }
}
