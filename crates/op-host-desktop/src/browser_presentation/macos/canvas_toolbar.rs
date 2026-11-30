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
    device: Retained<ChromeButton>,
    zoom: Retained<ChromeButton>,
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
            strip: PaintView::new(mtm, chrome_widgets::STRIP, 14.0),
            device: icon(Icon::Desktop, "Change Browser device", Treatment::Plain),
            zoom: title("100%", "Browser page zoom", Treatment::Plain),
            present: icon(Icon::Expand, "Present Browser", Treatment::Plain),
            exit: title("Esc", "Exit Browser preview (Esc)", Treatment::Outline),
            pick: icon(Icon::Pick, "Pick Browser element", Treatment::Outline),
            screenshot: icon(
                Icon::Camera,
                "Capture Browser screenshot",
                Treatment::Outline,
            ),
            import: title(
                "Import",
                "Import editable Browser content",
                Treatment::Outline,
            ),
            status: chrome_widgets::label(mtm, "", 10.0, false, chrome_widgets::TEXT, false, false),
            live: Cell::new(false),
        }
    }

    pub(super) fn layout(&self, bounds: NSRect, page: NSRect, chrome: &Toolbar, live: bool) {
        self.live.set(live);
        let w = bounds.size.width;
        let strip_y =
            (page.origin.y + page.size.height + 4.0).min((bounds.size.height - 25.0).max(0.0));
        let footer_y = (page.origin.y - 23.0).max(0.0);
        let footer_x = ((w - 106.0) * 0.5).max(0.0);
        // Narrow or heavily clipped layers keep the address and Esc first.
        let full = w >= 300.0;
        let compact = w >= 166.0;
        let left = if full {
            73.0
        } else if compact {
            30.0
        } else {
            6.0
        };
        let right = if full {
            136.0
        } else if compact {
            62.0
        } else {
            35.0
        };
        // SAFETY: page, strip and footer are unscaled local AppKit points.
        unsafe {
            self.strip.setFrame(rect(0.0, strip_y, w, 25.0));
            chrome.back.setFrame(rect(4.0, strip_y + 2.0, 20.0, 21.0));
            chrome
                .forward
                .setFrame(rect(24.0, strip_y + 2.0, 20.0, 21.0));
            chrome.reload.setFrame(rect(
                if full { 46.0 } else { 4.0 },
                strip_y + 2.0,
                23.0,
                21.0,
            ));
            chrome
                .address
                .setFrame(rect(left, strip_y + 3.0, (w - left - right).max(1.0), 19.0));
            self.device.setFrame(rect(
                w - if full { 134.0 } else { 60.0 },
                strip_y + 2.0,
                25.0,
                21.0,
            ));
            self.zoom
                .setFrame(rect(w - 109.0, strip_y + 2.0, 45.0, 21.0));
            self.present
                .setFrame(rect(w - 64.0, strip_y + 2.0, 25.0, 21.0));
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
            chrome.back.setHidden(!live || !full);
            chrome.forward.setHidden(!live || !full);
            chrome.reload.setHidden(!live || !compact);
            self.device.setHidden(!live || !compact);
            self.zoom.setHidden(!live || !full);
            self.present.setHidden(!live || !full);
            self.exit.setHidden(!live);
            self.pick.setHidden(!live || w < 108.0);
            self.screenshot.setHidden(!live || w < 108.0);
            self.import.setHidden(!live || w < 108.0);
            self.status
                .setHidden(!live || self.status.stringValue().is_empty());
        }
    }

    fn controls(&self) -> [(&NSControl, Sel); 7] {
        [
            (&self.device, sel!(changeBrowserDevice:)),
            (&self.zoom, sel!(showBrowserMore:)),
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
            for view in [&*chrome.back, &*chrome.forward, &*chrome.reload] {
                panel.addSubview(view);
            }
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

    pub(super) fn sync(&self, device: Device, zoom: f64, pick: PickState, ready: bool) {
        let icon = match device {
            Device::Responsive => Icon::Desktop,
            Device::Phone => Icon::Phone,
            Device::Tablet => Icon::Tablet,
        };
        self.device.set_icon(icon, false);
        self.pick.set_icon(Icon::Pick, pick != PickState::Idle);
        // SAFETY: these controls are mutated only on the main thread.
        unsafe {
            let zoom = NSString::from_str(&format!("{:.0}%", zoom * 100.0));
            if self.zoom.title() != zoom {
                self.zoom.setTitle(&zoom);
            }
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
