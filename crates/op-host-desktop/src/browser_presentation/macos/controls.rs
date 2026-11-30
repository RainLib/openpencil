//! The AppKit views only lay out and display controls. Target/actions are
//! handled by the session's retained, main-thread delegate.

use objc2::{
    declare_class, msg_send, msg_send_id, mutability,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel, ClassType, DeclaredClass,
};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSDragOperation, NSDraggingDestination, NSDraggingInfo,
    NSEvent, NSMenu, NSPopUpButton, NSRectFill, NSResponder, NSTextField, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};

use super::{delegate::Delegate, Mode};

const PRESENT_TOOLBAR: f64 = 61.0;
const SIDEBAR_TOOLBAR: f64 = 87.0;
const LEFT: f64 = 86.0; // Keep the native traffic lights free.

pub(super) const ZOOMS: &[(&str, f64)] = &[
    ("100%", 1.0),
    ("10%", 0.1),
    ("25%", 0.25),
    ("50%", 0.50),
    ("75%", 0.75),
    ("125%", 1.25),
    ("150%", 1.5),
];

declare_class!(
    pub(super) struct PresentationView;

    unsafe impl ClassType for PresentationView {
        #[inherits(NSResponder, NSObject)]
        type Super = NSView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "OpenPencilBrowserPresentationView";
    }
    impl DeclaredClass for PresentationView { type Ivars = (); }
    unsafe impl NSObjectProtocol for PresentationView {}

    unsafe impl PresentationView {
        #[method(isOpaque)]
        fn is_opaque(&self) -> bool { true }

        #[method(drawRect:)]
        fn draw_rect(&self, dirty: NSRect) {
            // SAFETY: AppKit supplies this view's drawing context for drawRect.
            unsafe {
                NSColor::controlBackgroundColor().setFill();
                NSRectFill(dirty);
            }
        }
    }
);

impl PresentationView {
    pub(super) fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let view = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: initialize the allocated NSView subclass on the main thread.
        unsafe {
            let view: Retained<Self> = msg_send_id![super(view), initWithFrame: frame];
            view.setWantsLayer(true);
            if view.respondsToSelector(sel!(setClipsToBounds:)) {
                view.setClipsToBounds(true);
            }
            view
        }
    }

    pub(super) fn set_corner_radius(&self, radius: f64) {
        // SAFETY: wantsLayer was set at construction. AppKit owns this
        // backing CALayer on the main thread. These are public selectors.
        unsafe {
            let layer: *mut AnyObject = msg_send![self, layer];
            if let Some(layer) = layer.as_ref() {
                let _: () = msg_send![layer, setCornerRadius: radius];
                let _: () = msg_send![layer, setMasksToBounds: objc2::runtime::Bool::YES];
            }
        }
    }
}

declare_class!(
    pub(super) struct BrowserView;

    unsafe impl ClassType for BrowserView {
        #[inherits(NSView, NSResponder, NSObject)]
        type Super = WKWebView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "OpenPencilBrowserPresentationWebView";
    }
    impl DeclaredClass for BrowserView { type Ivars = (); }
    unsafe impl NSObjectProtocol for BrowserView {}

    unsafe impl BrowserView {
        // Remove WebKit's auxiliary open-in-new-window and save-to-disk
        // commands. Regular links and keyboard text editing remain native.
        #[method_id(menuForEvent:)]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            None
        }
    }

    unsafe impl NSDraggingDestination for BrowserView {
        #[method(draggingEntered:)]
        fn dragging_entered(&self, _sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::None
        }

        #[method(draggingUpdated:)]
        fn dragging_updated(&self, _sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::None
        }

        #[method(prepareForDragOperation:)]
        fn prepare_drag(&self, _sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            false
        }

        #[method(performDragOperation:)]
        fn perform_drag(&self, _sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            false
        }
    }
);

impl BrowserView {
    pub(super) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let view = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: create a distinct, ephemeral WebKit data store for this
        // session. No persistent user scripts, message handlers or custom schemes.
        unsafe {
            let config = WKWebViewConfiguration::new();
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore());
            config
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(false);
            let view: Retained<Self> =
                msg_send_id![super(view), initWithFrame: NSRect::ZERO, configuration: &*config];
            view.setAllowsBackForwardNavigationGestures(false);
            view.setAllowsLinkPreview(false);
            view
        }
    }
}

pub(super) struct Toolbar {
    pub(super) address: Retained<NSTextField>,
    pub(super) back: Retained<NSButton>,
    pub(super) forward: Retained<NSButton>,
    pub(super) reload: Retained<NSButton>,
    exit: Retained<NSButton>,
    status: Retained<NSTextField>,
    extra: Extra,
}

enum Extra {
    Present {
        sidebar: Option<Retained<NSButton>>,
    },
    Sidebar {
        device: Retained<NSButton>,
        zoom: Retained<NSPopUpButton>,
        pick: Retained<NSButton>,
        reproduce: Retained<NSButton>,
        screenshot: Retained<NSPopUpButton>,
    },
}

impl Toolbar {
    pub(super) fn new(mtm: MainThreadMarker, mode: Mode, handoff: bool) -> Self {
        let sidebar = mode == Mode::Sidebar;
        let nav = |symbol, title| button(mtm, if sidebar { symbol } else { title }, title);
        let back = nav("‹", "Back");
        let forward = nav("›", "Forward");
        let reload = nav("↻", "Reload");
        let exit = if sidebar {
            button(mtm, "×", "Close Browser")
        } else {
            button(mtm, "Exit to design", "Exit to design")
        };
        // SAFETY: instantiate native controls with geometry in AppKit points.
        unsafe {
            let address = NSTextField::initWithFrame(mtm.alloc(), NSRect::ZERO);
            address.setEditable(true);
            address.setSelectable(true);
            address.setBezeled(true);
            address.setUsesSingleLineMode(true);
            if let Some(cell) = address.cell() {
                // Loss of focus (including Esc) must not submit a draft URL.
                cell.setSendsActionOnEndEditing(false);
            }
            address.setPlaceholderString(Some(&NSString::from_str("Enter website URL")));
            address.setAccessibilityLabel(Some(&NSString::from_str("Browser address")));
            address.setToolTip(Some(&NSString::from_str(
                "Enter an HTTP or HTTPS address (⌘L)",
            )));
            let status =
                NSTextField::labelWithString(&NSString::from_str("Preparing Browser…"), mtm);
            Self {
                address,
                back,
                forward,
                reload,
                exit,
                status,
                extra: if sidebar {
                    Extra::Sidebar {
                        device: button(mtm, "Desktop", "Change preview device"),
                        zoom: popup(
                            mtm,
                            "Browser zoom",
                            false,
                            ZOOMS.iter().map(|&(name, _)| name),
                        ),
                        pick: button(mtm, "⌖", "Select an element"),
                        reproduce: button(mtm, "Reproduce", "Reproduce on canvas"),
                        screenshot: popup(
                            mtm,
                            "Screenshot",
                            true,
                            ["Screenshot", "Visible Area", "Full Page"],
                        ),
                    }
                } else {
                    Extra::Present {
                        sidebar: handoff.then(|| button(mtm, "Open in sidebar", "Open in sidebar")),
                    }
                },
            }
        }
    }

    pub(super) fn layout(&self, bounds: NSRect) -> NSRect {
        let (w, h) = (bounds.size.width, bounds.size.height);
        let y = h - 36.0;
        // SAFETY: these are our AppKit controls, in AppKit points.
        unsafe {
            let h = match &self.extra {
                Extra::Present { sidebar } => {
                    self.back.setFrame(rect(LEFT, y, 56.0, 28.0));
                    self.forward.setFrame(rect(LEFT + 59.0, y, 68.0, 28.0));
                    self.reload.setFrame(rect(LEFT + 130.0, y, 65.0, 28.0));
                    self.exit.setFrame(rect(w - 102.0, y, 92.0, 28.0));
                    let end = if let Some(sidebar) = sidebar {
                        sidebar.setFrame(rect(w - 217.0, y, 112.0, 28.0));
                        w - 219.0
                    } else {
                        w - 105.0
                    };
                    self.address.setFrame(rect(
                        LEFT + 202.0,
                        y + 2.0,
                        (end - LEFT - 202.0).max(1.0),
                        24.0,
                    ));
                    self.status
                        .setFrame(rect(14.0, h - 55.0, (w - 28.0).max(1.0), 18.0));
                    h - PRESENT_TOOLBAR
                }
                Extra::Sidebar {
                    device,
                    zoom,
                    pick,
                    reproduce,
                    screenshot,
                } => {
                    let narrow = w < 400.0;
                    self.back.setHidden(narrow);
                    self.forward.setHidden(narrow);
                    self.reload.setHidden(narrow);
                    pick.setFrame(rect(7.0, y, 29.0, 28.0));
                    self.back.setFrame(rect(37.0, y, 27.0, 28.0));
                    self.forward.setFrame(rect(64.0, y, 27.0, 28.0));
                    self.reload.setFrame(rect(91.0, y, 28.0, 28.0));
                    let address_x = if narrow { 40.0 } else { 123.0 };
                    self.address.setFrame(rect(
                        address_x,
                        y,
                        (w - address_x - 39.0).max(1.0),
                        28.0,
                    ));
                    self.exit.setFrame(rect(w - 35.0, y, 28.0, 28.0));
                    device.setFrame(rect(7.0, y - 27.0, 76.0, 28.0));
                    zoom.setFrame(rect(85.0, y - 27.0, 65.0, 28.0));
                    let (action_width, label) = if w < 560.0 {
                        (82.0, "Reproduce")
                    } else {
                        (145.0, "Reproduce on canvas")
                    };
                    reproduce.setTitle(&NSString::from_str(label));
                    reproduce.setFrame(rect(152.0, y - 27.0, action_width, 28.0));
                    let capture_x = 154.0 + action_width;
                    screenshot.setFrame(rect(
                        capture_x,
                        y - 27.0,
                        (w - capture_x - 5.0).clamp(1.0, 118.0),
                        28.0,
                    ));
                    self.status
                        .setFrame(rect(10.0, h - 84.0, (w - 20.0).max(1.0), 18.0));
                    h - SIDEBAR_TOOLBAR
                }
            };
            rect(0.0, 0.0, w, h.max(0.0))
        }
    }

    pub(super) fn attach(&self, panel: &NSView, target: &Delegate) {
        // SAFETY: the Session retains this delegate while assigned as the
        // controls' non-owning target. It clears targets before releasing it.
        unsafe {
            let target: Option<&AnyObject> = Some(target);
            self.address.setTarget(target);
            self.address.setAction(Some(sel!(submitAddress:)));
            self.back.setTarget(target);
            self.back.setAction(Some(sel!(goBack:)));
            self.forward.setTarget(target);
            self.forward.setAction(Some(sel!(goForward:)));
            self.reload.setTarget(target);
            self.reload.setAction(Some(sel!(reloadPage:)));
            self.exit.setTarget(target);
            self.exit.setAction(Some(sel!(closeBrowser:)));
            panel.addSubview(&self.back);
            panel.addSubview(&self.forward);
            panel.addSubview(&self.reload);
            panel.addSubview(&self.address);
            panel.addSubview(&self.exit);
            panel.addSubview(&self.status);
            let bind = |control: &objc2_app_kit::NSControl, action| {
                control.setTarget(target);
                control.setAction(Some(action));
                panel.addSubview(control);
            };
            match &self.extra {
                Extra::Present { sidebar } => {
                    if let Some(sidebar) = sidebar {
                        bind(sidebar, sel!(openBrowserSidebar:));
                    }
                }
                Extra::Sidebar {
                    device,
                    zoom,
                    pick,
                    reproduce,
                    screenshot,
                } => {
                    bind(device, sel!(changeBrowserDevice:));
                    bind(zoom, sel!(changeBrowserZoom:));
                    bind(pick, sel!(pickBrowserElement:));
                    bind(reproduce, sel!(reproduceBrowser:));
                    panel.addSubview(screenshot);
                    screenshot.setAutoenablesItems(false);
                    for (at, action) in [(1, sel!(screenshotVisible:)), (2, sel!(screenshotPage:))]
                    {
                        if let Some(item) = screenshot.itemAtIndex(at) {
                            item.setTarget(target);
                            item.setAction(Some(action));
                        }
                    }
                }
            }
        }
    }

    pub(super) fn detach(&self) {
        // SAFETY: each target previously pointed at the session delegate.
        unsafe {
            self.address.setTarget(None);
            self.back.setTarget(None);
            self.forward.setTarget(None);
            self.reload.setTarget(None);
            self.exit.setTarget(None);
            match &self.extra {
                Extra::Present { sidebar } => {
                    if let Some(sidebar) = sidebar {
                        sidebar.setTarget(None);
                    }
                }
                Extra::Sidebar {
                    device,
                    zoom,
                    pick,
                    reproduce,
                    screenshot,
                } => {
                    device.setTarget(None);
                    zoom.setTarget(None);
                    pick.setTarget(None);
                    reproduce.setTarget(None);
                    for index in [1, 2] {
                        if let Some(item) = screenshot.itemAtIndex(index) {
                            item.setTarget(None);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn status(&self, text: &str) {
        // SAFETY: UI updates stay on the AppKit main thread.
        unsafe { self.status.setStringValue(&NSString::from_str(text)) };
    }

    pub(super) fn sync_sidebar(
        &self,
        device_name: &str,
        zoom_value: f64,
        pick_title: &str,
        ready: bool,
        selected: bool,
    ) {
        if let Extra::Sidebar {
            device,
            zoom,
            pick,
            reproduce,
            screenshot,
        } = &self.extra
        {
            // SAFETY: all controls belong to the current AppKit toolbar.
            unsafe {
                device.setTitle(&NSString::from_str(device_name));
                let index = ZOOMS
                    .iter()
                    .position(|&(_, v)| v == zoom_value)
                    .unwrap_or_else(|| {
                        let title = NSString::from_str(&format!("{:.0}%", zoom_value * 100.0));
                        if let Some(item) = zoom.itemAtIndex(ZOOMS.len() as isize) {
                            item.setTitle(&title);
                        } else {
                            zoom.addItemWithTitle(&title);
                        }
                        ZOOMS.len()
                    });
                if let Some(item) = zoom.itemAtIndex(1) {
                    item.setEnabled(device_name != "Desktop");
                }
                zoom.selectItemAtIndex(index as isize);
                let (label, icon) = match pick_title {
                    "Cancel" => ("Cancel element pick", "×"),
                    "Clear" => ("Clear selected web element", "✓"),
                    _ => ("Select an element", "⌖"),
                };
                pick.setTitle(&NSString::from_str(icon));
                pick.setAccessibilityLabel(Some(&NSString::from_str(label)));
                pick.setToolTip(Some(&NSString::from_str(label)));
                pick.setEnabled(ready);
                reproduce.setEnabled(ready);
                screenshot.setEnabled(ready);
                // Pull-down stays labeled Screenshot; replace the first
                // operation with a selection-specific capture when picked.
                if let Some(item) = screenshot.itemAtIndex(1) {
                    item.setTitle(&NSString::from_str(if selected {
                        "Selected Element"
                    } else {
                        "Visible Area"
                    }));
                }
                if let Some(item) = screenshot.itemAtIndex(2) {
                    item.setHidden(selected);
                }
            }
        }
    }

    pub(super) fn zoom_selection(&self) -> Option<usize> {
        let Extra::Sidebar { zoom, .. } = &self.extra else {
            return None;
        };
        // SAFETY: invoked from this native control's AppKit action.
        unsafe { usize::try_from(zoom.indexOfSelectedItem()).ok() }
    }
}

fn button(mtm: MainThreadMarker, title: &str, label: &str) -> Retained<NSButton> {
    // SAFETY: new main-thread AppKit control, with actions assigned later.
    unsafe {
        let button =
            NSButton::buttonWithTitle_target_action(&NSString::from_str(title), None, None, mtm);
        button.setAccessibilityLabel(Some(&NSString::from_str(label)));
        button.setToolTip(Some(&NSString::from_str(label)));
        button
    }
}

fn popup<'a>(
    mtm: MainThreadMarker,
    label: &str,
    pulls_down: bool,
    items: impl IntoIterator<Item = &'a str>,
) -> Retained<NSPopUpButton> {
    // SAFETY: new main-thread control with static, native menu items.
    unsafe {
        let popup = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, pulls_down);
        for title in items {
            popup.addItemWithTitle(&NSString::from_str(title));
        }
        popup.setAccessibilityLabel(Some(&NSString::from_str(label)));
        popup.setToolTip(Some(&NSString::from_str(label)));
        popup
    }
}

pub(super) fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
