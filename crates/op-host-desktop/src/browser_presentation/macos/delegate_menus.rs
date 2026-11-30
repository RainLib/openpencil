//! Menus are built on demand from the mounted session, not OS history.

use std::ptr;

use objc2::{msg_send, rc::Retained, runtime::Sel, sel, ClassType, DeclaredClass};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSButton,
    NSControlStateValueOn, NSMenu, NSMenuItem,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSString};
use objc2_web_kit::WKBackForwardListItem;

use super::picker::PickState;
use super::{surface::page_title, CaptureKind, Delegate, Device, Phase, ZOOMS};

impl Delegate {
    pub(super) fn show_more_menu(&self, button: &NSButton) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let state = self.ivars();
        let menu = native_menu(mtm, "More Browser actions");
        self.menu_item(
            mtm,
            &menu,
            "Focus Address",
            Some(sel!(focusBrowserAddress:)),
            self.address_enabled(),
        );
        if self.start_switch_available() {
            let label = if !state.show_start.get() {
                "Show Start Page"
            } else if matches!(*state.phase.borrow(), Phase::Page) {
                "Show Current Page"
            } else {
                "Show Page Error"
            };
            self.menu_item(mtm, &menu, label, Some(sel!(toggleBrowserStart:)), true);
        }

        // Navigation stays available here when the sidebar hides those buttons.
        let web = state.web.load().filter(|_| self.accepting_navigation());
        let (back, forward) = web.as_ref().map_or((false, false), |web| {
            // SAFETY: these states belong to the retained session WebView.
            unsafe { (web.canGoBack(), web.canGoForward()) }
        });
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        self.menu_item(mtm, &menu, "Back", Some(sel!(goBack:)), back);
        self.menu_item(mtm, &menu, "Forward", Some(sel!(goForward:)), forward);
        self.menu_item(
            mtm,
            &menu,
            "Reload",
            Some(sel!(reloadPage:)),
            web.as_ref().is_some_and(|w| self.can_reload(w)),
        );

        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let zoom = native_menu(mtm, "Page Zoom");
        let current = state.zoom.get();
        let mut known = false;
        for (at, &(label, value)) in ZOOMS.iter().enumerate() {
            if state.device.get() == Device::Responsive && value < 0.25 {
                continue;
            }
            let item = self.menu_item(mtm, &zoom, label, Some(sel!(changeBrowserZoom:)), true);
            // SAFETY: only this local menu reads these tags and check states.
            unsafe {
                item.setTag(at as isize);
                if (value - current).abs() < 0.0001 {
                    item.setState(NSControlStateValueOn);
                    known = true;
                }
            }
        }
        if !known {
            let custom = self.menu_item(
                mtm,
                &zoom,
                &format!("{:.0}% (Current)", current * 100.0),
                None,
                false,
            );
            unsafe { custom.setState(NSControlStateValueOn) };
        }
        self.menu_item(mtm, &menu, "Page Zoom", None, true)
            .setSubmenu(Some(&zoom));
        show(&menu, button);
    }

    pub(super) fn show_capture_menu(&self, button: &NSButton) {
        if self.capture_web().is_none() {
            return;
        }
        match self.picker().state() {
            PickState::Selecting => return,
            PickState::Selected => {
                // Existing raster capture uses the actual picked DOM element.
                self.send(super::BrowserAction::Capture(CaptureKind::Visible));
                return;
            }
            PickState::Idle => {}
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let menu = native_menu(mtm, "Screenshot");
        self.menu_item(mtm, &menu, "Full Page", Some(sel!(screenshotPage:)), true);
        self.menu_item(
            mtm,
            &menu,
            "Visible Area",
            Some(sel!(screenshotVisible:)),
            true,
        );
        show(&menu, button);
    }

    pub(super) fn show_history_menu(&self, button: &NSButton) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(web) = self
            .ivars()
            .web
            .load()
            .filter(|_| self.accepting_navigation())
        else {
            return;
        };
        let menu = native_menu(mtm, "Session History");
        // SAFETY: WebKit's arrays own the live item objects. The menu's
        // representedObject retains each selected item while tracking.
        unsafe {
            let list = web.backForwardList();
            let earlier = list.backList();
            let forward = list.forwardList();
            let entries = earlier.to_vec();
            for item in &entries[entries.len().saturating_sub(8)..] {
                self.history_row(mtm, &menu, item, false);
            }
            if let Some(item) = list.currentItem() {
                self.history_row(mtm, &menu, &item, true);
            }
            let entries = forward.to_vec();
            for item in entries.into_iter().take(8) {
                self.history_row(mtm, &menu, item, false);
            }
            if menu.numberOfItems() == 0 {
                self.menu_item(mtm, &menu, "No pages in this session", None, false);
            }
        }
        show(&menu, button);
    }

    fn history_row(
        &self,
        mtm: MainThreadMarker,
        menu: &NSMenu,
        item: &WKBackForwardListItem,
        current: bool,
    ) {
        // SAFETY: all menu and WebKit objects are main-thread and retained
        // by the WebKit list (then by the menu for the duration of tracking).
        unsafe {
            let url = item.URL();
            if self.check_frame(Some(&url), true).is_err() {
                return;
            }
            let Some(address) = url.absoluteString() else {
                return;
            };
            let Ok(url) = self.ivars().policy.address(&address.to_string()) else {
                return;
            };
            let title = item.title().map(|value| value.to_string());
            let label = page_title(title.as_deref(), &url);
            let row = self.menu_item(mtm, menu, &label, Some(sel!(goToBrowserHistoryItem:)), true);
            row.setRepresentedObject(Some(item));
            row.setToolTip(Some(&address));
            if current {
                row.setState(NSControlStateValueOn);
            }
        }
    }

    pub(super) fn jump_to_history_item(&self, sender: &NSMenuItem) {
        let Some(web) = self
            .ivars()
            .web
            .load()
            .filter(|_| self.accepting_navigation())
        else {
            return;
        };
        // SAFETY: validate the represented object's class before casting.
        unsafe {
            let Some(item) = sender.representedObject() else {
                return;
            };
            let is_history_item: bool =
                msg_send![&*item, isKindOfClass: WKBackForwardListItem::class()];
            if !is_history_item {
                return;
            }
            let entry = &*ptr::from_ref(&*item).cast::<WKBackForwardListItem>();
            let url = entry.URL();
            if self.check_frame(Some(&url), true).is_err() {
                return;
            }
            self.leave_start(&web);
            let already_current = web
                .backForwardList()
                .currentItem()
                .is_some_and(|current| ptr::eq(&*current, entry));
            if !already_current {
                let _ = web.goToBackForwardListItem(entry);
            } else if matches!(*self.ivars().phase.borrow(), Phase::Failed(_)) {
                self.load_url(&web, url);
            }
            self.focus_web(&web);
        }
    }

    fn menu_item(
        &self,
        mtm: MainThreadMarker,
        menu: &NSMenu,
        label: &str,
        action: Option<Sel>,
        enabled: bool,
    ) -> Retained<NSMenuItem> {
        // SAFETY: menus track synchronously and are released before this
        // delegate's action returns, so the non-owning targets remain live.
        unsafe {
            let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc(),
                &NSString::from_str(label),
                action,
                &NSString::from_str(""),
            );
            if action.is_some() {
                item.setTarget(Some(self));
            }
            item.setEnabled(enabled);
            menu.addItem(&item);
            item
        }
    }
}

fn native_menu(mtm: MainThreadMarker, title: &str) -> Retained<NSMenu> {
    // SAFETY: create a main-thread menu on the sidebar's supported OS.
    unsafe {
        let menu = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(title));
        menu.setAutoenablesItems(false);
        menu.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua).as_deref());
        menu
    }
}

fn show(menu: &NSMenu, button: &NSButton) {
    // SAFETY: anchor just below the native control and let AppKit handle
    // mouse, keyboard, focus and positioning next to the screen edge.
    unsafe {
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(0.0, -2.0), Some(button))
    };
}
