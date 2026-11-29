//! The AppKit views only lay out and display controls. Target/actions are
//! handled by the session's retained, main-thread delegate.

use objc2::{
    declare_class, msg_send_id, mutability,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel, ClassType, DeclaredClass,
};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions as Mask, NSButton, NSColor, NSDragOperation,
    NSDraggingDestination, NSDraggingInfo, NSEvent, NSMenu, NSRectFill, NSResponder, NSTextField,
    NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};

use super::delegate::Delegate;

const TOOLBAR_HEIGHT: f64 = 61.0;
const LEFT: f64 = 86.0; // Keep the native traffic lights free.
const RIGHT: f64 = 10.0;
const BUTTON_GAP: f64 = 3.0;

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
            view.setAutoresizingMask(Mask::NSViewHeightSizable | Mask::NSViewWidthSizable);
            view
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
    pub(super) fn new(mtm: MainThreadMarker, bounds: NSRect) -> Retained<Self> {
        let frame = rect(
            0.0,
            0.0,
            bounds.size.width,
            (bounds.size.height - TOOLBAR_HEIGHT).max(0.0),
        );
        let view = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: create a distinct, ephemeral WebKit data store for this
        // session. No injected scripts, message handlers, or custom schemes.
        unsafe {
            let config = WKWebViewConfiguration::new();
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore());
            config
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(false);
            let view: Retained<Self> =
                msg_send_id![super(view), initWithFrame: frame, configuration: &*config];
            view.setAutoresizingMask(Mask::NSViewHeightSizable | Mask::NSViewWidthSizable);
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
}

impl Toolbar {
    pub(super) fn new(mtm: MainThreadMarker, bounds: NSRect, url: &str) -> Self {
        let y = bounds.size.height - 36.0;
        let width = bounds.size.width;
        let top = Mask::NSViewMinYMargin;
        let back = button(mtm, "Back", rect(LEFT, y, 56.0, 28.0), top);
        let forward_x = LEFT + 56.0 + BUTTON_GAP;
        let forward = button(mtm, "Forward", rect(forward_x, y, 68.0, 28.0), top);
        let reload_x = forward_x + 68.0 + BUTTON_GAP;
        let reload = button(mtm, "Reload", rect(reload_x, y, 65.0, 28.0), top);
        let exit_x = width - RIGHT - 92.0;
        let exit = button(
            mtm,
            "Exit to design",
            rect(exit_x, y, 92.0, 28.0),
            top | Mask::NSViewMinXMargin,
        );
        let address_x = reload_x + 65.0 + BUTTON_GAP + 4.0;
        // SAFETY: instantiate native controls with geometry in AppKit points.
        unsafe {
            let address = NSTextField::initWithFrame(
                mtm.alloc(),
                rect(
                    address_x,
                    y + 2.0,
                    (exit_x - address_x - 7.0).max(1.0),
                    24.0,
                ),
            );
            address.setEditable(true);
            address.setSelectable(true);
            address.setBezeled(true);
            address.setUsesSingleLineMode(true);
            if let Some(cell) = address.cell() {
                // Loss of focus (including Esc) must not submit a draft URL.
                cell.setSendsActionOnEndEditing(false);
            }
            address.setAutoresizingMask(top | Mask::NSViewWidthSizable);
            address.setStringValue(&NSString::from_str(url));
            address.setAccessibilityLabel(Some(&NSString::from_str("Browser address")));
            address.setToolTip(Some(&NSString::from_str(
                "Enter an HTTP or HTTPS address (⌘L)",
            )));
            let status =
                NSTextField::labelWithString(&NSString::from_str("Preparing Browser…"), mtm);
            status.setFrame(rect(
                14.0,
                bounds.size.height - 55.0,
                (width - 28.0).max(1.0),
                18.0,
            ));
            status.setAutoresizingMask(top | Mask::NSViewWidthSizable);
            Self {
                address,
                back,
                forward,
                reload,
                exit,
                status,
            }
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
            self.exit.setAction(Some(sel!(exitPresentation:)));
            panel.addSubview(&self.back);
            panel.addSubview(&self.forward);
            panel.addSubview(&self.reload);
            panel.addSubview(&self.address);
            panel.addSubview(&self.exit);
            panel.addSubview(&self.status);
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
        }
    }

    pub(super) fn status(&self, text: &str) {
        // SAFETY: UI updates stay on the AppKit main thread.
        unsafe { self.status.setStringValue(&NSString::from_str(text)) };
    }
}

fn button(mtm: MainThreadMarker, title: &str, frame: NSRect, mask: Mask) -> Retained<NSButton> {
    // SAFETY: new main-thread AppKit control, with actions assigned later.
    unsafe {
        let button =
            NSButton::buttonWithTitle_target_action(&NSString::from_str(title), None, None, mtm);
        button.setFrame(frame);
        button.setAutoresizingMask(mask);
        button
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
