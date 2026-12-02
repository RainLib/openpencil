//! The AppKit views only lay out and display controls. Target/actions are
//! handled by the session's retained, main-thread delegate.

#[path = "browser_notice.rs"]
mod browser_notice;
#[path = "canvas_mask.rs"]
mod canvas_mask;
#[path = "canvas_toolbar.rs"]
mod canvas_toolbar;
#[path = "chrome_button.rs"]
mod chrome_button;
#[path = "chrome_icons.rs"]
mod chrome_icons;
#[path = "chrome_widgets.rs"]
mod chrome_widgets;
#[path = "feedback_surface.rs"]
mod feedback_surface;
#[path = "sidebar_toolbar.rs"]
mod sidebar_toolbar;
#[path = "sidebar_trail.rs"]
mod sidebar_trail;
#[path = "start_surface.rs"]
mod start_surface;
#[path = "toolbar_layout.rs"]
mod toolbar_layout;

use objc2::{
    declare_class, msg_send, msg_send_id, mutability,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject, Sel},
    sel, ClassType, DeclaredClass,
};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSControl, NSDragOperation, NSDraggingDestination,
    NSDraggingInfo, NSEvent, NSFocusRingType, NSFont, NSFontWeightSemibold,
    NSForegroundColorAttributeName, NSMenu, NSRectFill, NSResponder, NSTextField, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSAttributedString, NSDictionary, NSObject, NSObjectProtocol, NSPoint,
    NSRect, NSSize, NSString,
};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};
use std::cell::Cell;
use url::Url;

use self::{canvas_toolbar::CanvasToolbar, sidebar_toolbar::SidebarToolbar};
use super::{super::sidebar_layout::Device, delegate::Delegate, picker::PickState, Mode};

const PRESENT_TOOLBAR: f64 = 61.0;
const LEFT: f64 = 86.0; // Keep the native traffic lights free.

pub(super) struct PanelState {
    mode: Mode,
    canvas_live: Cell<bool>,
    mask: canvas_mask::CanvasMask,
}

pub(super) const ZOOMS: &[(&str, f64)] = &[
    ("10%", 0.1),
    ("25%", 0.25),
    ("50%", 0.50),
    ("75%", 0.75),
    ("100%", 1.0),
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
    impl DeclaredClass for PresentationView { type Ivars = PanelState; }
    unsafe impl NSObjectProtocol for PresentationView {}

    unsafe impl PresentationView {
        #[method(isOpaque)]
        fn is_opaque(&self) -> bool { self.ivars().mode != Mode::Canvas }

        #[method_id(hitTest:)]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: AppKit calls hitTest on an attached main-thread view.
            let local = self.convertPoint_fromView(point, unsafe { self.superview() }.as_deref());
            if self.accepts_canvas_input() && !self.chrome_at(local) {
                // SAFETY: AppKit supplies a point in this view's superview.
                unsafe { msg_send_id![super(self), hitTest: point] }
            } else {
                None
            }
        }

        #[method(drawRect:)]
        fn draw_rect(&self, dirty: NSRect) {
            if self.ivars().mode == Mode::Canvas {
                return;
            }
            // SAFETY: AppKit supplies this view's drawing context for drawRect.
            unsafe {
                let background = if self.ivars().mode == Mode::Sidebar {
                    chrome_widgets::color(chrome_widgets::PAGE)
                } else {
                    NSColor::controlBackgroundColor()
                };
                background.setFill();
                NSRectFill(dirty);
            }
        }
    }
);

impl PresentationView {
    pub(super) fn new(mtm: MainThreadMarker, frame: NSRect, mode: Mode) -> Retained<Self> {
        let view = mtm.alloc::<Self>().set_ivars(PanelState {
            mode,
            canvas_live: Cell::new(true),
            mask: canvas_mask::CanvasMask::default(),
        });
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

    pub(super) fn accepts_canvas_input(&self) -> bool {
        self.ivars().mode != Mode::Canvas || self.ivars().canvas_live.get()
    }

    pub(super) fn apply_canvas_mask(&self, surface: &super::canvas_view::CanvasSurface) {
        self.ivars().mask.update(self, surface);
    }

    pub(super) fn chrome_at(&self, local: NSPoint) -> bool {
        self.ivars().mask.covers(local)
    }

    pub(super) fn set_canvas_live(&self, live: bool) {
        self.ivars().canvas_live.set(live);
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

pub(super) struct CanvasPane {
    clip: Retained<PresentationView>,
    content: Retained<NSView>,
    outline: Retained<chrome_widgets::PaintView>,
    rounded_corners: Cell<Option<[bool; 4]>>,
    handle: Retained<chrome_widgets::PaintView>,
    expand: Retained<chrome_widgets::PaintView>,
}

impl CanvasPane {
    pub(super) fn new(mtm: MainThreadMarker, parent: &NSView, web: &WKWebView) -> Self {
        use chrome_icons::Icon;
        let clip = PresentationView::new(mtm, NSRect::ZERO, Mode::Canvas);
        clip.set_corner_radius(f64::from(
            op_editor_ui::widgets::browser_canvas::PREVIEW_RADIUS,
        ));
        let outline = chrome_widgets::PaintView::make(
            mtm,
            chrome_widgets::Paint {
                fill: None,
                radius: f64::from(op_editor_ui::widgets::browser_canvas::PREVIEW_RADIUS),
                flipped: false,
                outline: Some(0x3998fb),
                glyph: None,
            },
        );
        let handle = chrome_widgets::mark(mtm, Icon::Move, 19.0, 0x3998fb, 18.0, 0xffffff);
        let expand = chrome_widgets::mark(
            mtm,
            Icon::Expand,
            15.0,
            chrome_widgets::STRIP,
            7.0,
            chrome_widgets::TEXT,
        );
        // SAFETY: all children are main-thread views attached to this panel.
        let content = unsafe {
            let content = NSView::initWithFrame(mtm.alloc(), NSRect::ZERO);
            content.addSubview(web);
            clip.addSubview(&content);
            parent.addSubview(&clip);
            parent.addSubview(&outline);
            parent.addSubview(&handle);
            parent.addSubview(&expand);
            content
        };
        Self {
            clip,
            content,
            outline,
            rounded_corners: Cell::default(),
            handle,
            expand,
        }
    }

    pub(super) fn layout(
        &self,
        surface: super::canvas_view::CanvasSurface,
    ) -> (NSRect, NSRect, bool) {
        let (scaled, document) = super::canvas_view::content_frames(surface.page);
        let page = surface.local(surface.page.clip);
        let outline = surface.local(surface.page.projected);
        let corners = surface.page.visible_corners();
        // SAFETY: the clip keeps the page viewport distinct from the floating chrome.
        unsafe {
            if self.clip.frame() != page {
                self.clip.setFrame(page);
            }
            if self.outline.frame() != outline {
                self.outline.setFrame(outline);
            }
            if self.rounded_corners.replace(Some(corners)) != Some(corners) {
                let layer: *mut AnyObject = msg_send![&*self.clip, layer];
                if let Some(layer) = layer.as_ref() {
                    // The clip is unflipped, so its minY corners are at the bottom.
                    let [tl, tr, br, bl] = corners.map(usize::from);
                    let mask = bl | (br << 1) | (tl << 2) | (tr << 3);
                    let _: () = msg_send![layer, setMaskedCorners: mask];
                }
            }
            self.outline.setHidden(!surface.live);
            if self.content.frame() != scaled {
                self.content.setFrame(scaled);
            }
            if self.content.bounds() != document {
                self.content.setBounds(document);
            }
            self.handle
                .setHidden(surface.live || surface.handle.is_none());
            if let Some(handle) = surface.handle {
                self.handle.setFrame(surface.local(handle));
            }
            self.expand
                .setHidden(surface.live || surface.expand.is_none());
            if let Some(expand) = surface.expand {
                self.expand.setFrame(surface.local(expand));
            }
        }
        (document, page, surface.live)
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

pub(super) const MAX_RECENT: usize = 5;

pub(super) struct RecentPage {
    pub(super) url: Url,
    pub(super) title: String,
}

#[derive(Clone, Copy)]
pub(super) enum Surface<'a> {
    Preparing,
    Start,
    Loading,
    Failed(&'a str),
    Page,
}

pub(super) struct Toolbar {
    pub(super) address: Retained<NSTextField>,
    pub(super) back: Retained<NSButton>,
    pub(super) forward: Retained<NSButton>,
    pub(super) reload: Retained<NSButton>,
    extra: Extra,
}

enum Extra {
    Present {
        exit: Retained<NSButton>,
        status: Retained<NSTextField>,
        sidebar: Option<Retained<NSButton>>,
    },
    Canvas(CanvasToolbar),
    Sidebar(Box<SidebarToolbar>),
}

impl Toolbar {
    pub(super) fn new(mtm: MainThreadMarker, mode: Mode, handoff: bool) -> Self {
        let address = address_field(mtm, mode != Mode::Present);
        if mode == Mode::Sidebar {
            let sidebar = SidebarToolbar::new(mtm);
            return Self {
                address,
                back: Retained::into_super(sidebar.back.clone()),
                forward: Retained::into_super(sidebar.forward.clone()),
                reload: Retained::into_super(sidebar.reload.clone()),
                extra: Extra::Sidebar(Box::new(sidebar)),
            };
        }
        if mode == Mode::Canvas {
            use canvas_toolbar::nav_button;
            use chrome_icons::Icon;
            return Self {
                address,
                back: nav_button(mtm, Icon::Back, "Back"),
                forward: nav_button(mtm, Icon::Forward, "Forward"),
                reload: nav_button(mtm, Icon::Reload, "Reload Browser page"),
                extra: Extra::Canvas(CanvasToolbar::new(mtm)),
            };
        }
        let button = |title| button(mtm, title);
        // SAFETY: the Present controls remain standard AppKit controls.
        let status = unsafe {
            NSTextField::labelWithString(&NSString::from_str("Preparing Browser…"), mtm)
        };
        let extra = Extra::Present {
            exit: button("Exit to design"),
            status,
            sidebar: handoff.then(|| button("Open in sidebar")),
        };
        Self {
            address,
            back: button("Back"),
            forward: button("Forward"),
            reload: button("Reload"),
            extra,
        }
    }

    pub(super) fn update_trail(
        &self,
        target: &Delegate,
        trail: Option<(u64, u64, &super::picker::context::Trail)>,
    ) -> bool {
        match &self.extra {
            Extra::Sidebar(sidebar) => sidebar.trail.update(target, trail),
            _ => false,
        }
    }

    pub(super) fn layout(&self, bounds: NSRect, inline: Option<(NSRect, NSRect, bool)>) -> NSRect {
        let (w, h) = (bounds.size.width, bounds.size.height);
        let y = h - 36.0;
        match &self.extra {
            Extra::Sidebar(sidebar) => sidebar.layout(bounds, &self.address),
            Extra::Canvas(canvas) => {
                let (document, page, live) = inline.unwrap_or((bounds, bounds, false));
                canvas.layout(bounds, page, self, live);
                document
            }
            Extra::Present {
                exit,
                status,
                sidebar,
            } => {
                // SAFETY: these are our AppKit controls, in AppKit points.
                unsafe {
                    self.back.setFrame(rect(LEFT, y, 56.0, 28.0));
                    self.forward.setFrame(rect(LEFT + 59.0, y, 68.0, 28.0));
                    self.reload.setFrame(rect(LEFT + 130.0, y, 65.0, 28.0));
                    exit.setFrame(rect(w - 102.0, y, 92.0, 28.0));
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
                    status.setFrame(rect(14.0, h - 55.0, (w - 28.0).max(1.0), 18.0));
                }
                rect(0.0, 0.0, w, (h - PRESENT_TOOLBAR).max(0.0))
            }
        }
    }

    pub(super) fn attach(&self, panel: &NSView, target: &Delegate) {
        self.common_target(Some(target));
        match &self.extra {
            Extra::Sidebar(sidebar) => sidebar.attach(panel, &self.address, target),
            Extra::Canvas(canvas) => canvas.attach(panel, self, target),
            Extra::Present {
                exit,
                status,
                sidebar,
            } => {
                bind(exit, Some(target), sel!(closeBrowser:));
                // SAFETY: these are retained, native children of this panel.
                unsafe {
                    for control in [&*self.back, &*self.forward, &*self.reload] {
                        panel.addSubview(control);
                    }
                    panel.addSubview(&self.address);
                    panel.addSubview(exit);
                    panel.addSubview(status);
                }
                if let Some(sidebar) = sidebar {
                    bind(sidebar, Some(target), sel!(openBrowserSidebar:));
                    unsafe { panel.addSubview(sidebar) };
                }
            }
        }
    }

    pub(super) fn detach(&self) {
        self.common_target(None);
        match &self.extra {
            Extra::Sidebar(sidebar) => {
                sidebar.target(None);
                sidebar.show(Surface::Page, &[], false, ("", false), false);
            }
            Extra::Present { exit, sidebar, .. } => {
                bind(exit, None, sel!(closeBrowser:));
                if let Some(sidebar) = sidebar {
                    bind(sidebar, None, sel!(openBrowserSidebar:));
                }
            }
            Extra::Canvas(canvas) => canvas.detach(),
        }
    }

    fn common_target(&self, target: Option<&Delegate>) {
        bind(&self.address, target, sel!(submitAddress:));
        bind(&self.back, target, sel!(goBack:));
        bind(&self.forward, target, sel!(goForward:));
        bind(&self.reload, target, sel!(reloadPage:));
    }

    pub(super) fn show(
        &self,
        surface: Surface<'_>,
        recent: &[RecentPage],
        can_enter: bool,
        notice: (&str, bool),
        capture_busy: bool,
    ) {
        match &self.extra {
            Extra::Sidebar(sidebar) => {
                sidebar.show(surface, recent, can_enter, notice, capture_busy)
            }
            Extra::Present { status, .. } | Extra::Canvas(CanvasToolbar { status, .. }) => {
                let hidden = matches!(&self.extra, Extra::Canvas(canvas) if !canvas.live.get());
                let text = match surface {
                    Surface::Preparing => "Preparing Browser…",
                    Surface::Start if notice.0.is_empty() => "Enter a URL to browse.",
                    Surface::Loading => "Loading…",
                    Surface::Failed(message) => message,
                    _ => notice.0,
                };
                // SAFETY: update the native Browser status label.
                unsafe {
                    status.setStringValue(&NSString::from_str(text));
                    status.setHidden(hidden || text.is_empty());
                }
            }
        }
    }

    pub(super) fn sync_preview(&self, device: Device, zoom: f64, pick: PickState, ready: bool) {
        match &self.extra {
            Extra::Sidebar(sidebar) => sidebar.sync(device, pick, ready),
            Extra::Canvas(canvas) => canvas.sync(device, zoom, pick, ready),
            _ => {}
        }
    }

    pub(super) fn set_history_enabled(&self, enabled: bool) {
        if let Extra::Sidebar(sidebar) = &self.extra {
            sidebar.history_enabled(enabled);
        }
    }

    pub(super) fn set_sidebar_expanded(&self, expanded: bool) {
        if let Extra::Sidebar(sidebar) = &self.extra {
            sidebar.set_expanded(expanded);
        }
    }
}

fn address_field(mtm: MainThreadMarker, sidebar: bool) -> Retained<NSTextField> {
    // SAFETY: instantiate the real editable native field in AppKit points.
    unsafe {
        let address = NSTextField::initWithFrame(mtm.alloc(), NSRect::ZERO);
        address.setEditable(true);
        address.setSelectable(true);
        address.setUsesSingleLineMode(true);
        address.setBezeled(!sidebar);
        if sidebar {
            address.setBordered(false);
            address.setDrawsBackground(false);
            address.setFocusRingType(NSFocusRingType::Exterior);
            address.setFont(Some(&NSFont::systemFontOfSize_weight(
                12.0,
                NSFontWeightSemibold,
            )));
            address.setTextColor(Some(&chrome_widgets::color(chrome_widgets::TEXT)));
            let attributes = NSDictionary::from_vec(
                &[NSForegroundColorAttributeName],
                vec![Retained::cast(chrome_widgets::color(chrome_widgets::MUTED))],
            );
            let placeholder = NSAttributedString::initWithString_attributes(
                mtm.alloc(),
                &NSString::from_str("Enter a URL"),
                Some(&attributes),
            );
            address.setPlaceholderAttributedString(Some(&placeholder));
        } else {
            address.setPlaceholderString(Some(&NSString::from_str("Enter website URL")));
        }
        if let Some(cell) = address.cell() {
            // Loss of focus (including Esc) must not submit a draft URL.
            cell.setSendsActionOnEndEditing(false);
        }
        address.setAccessibilityLabel(Some(&NSString::from_str("Browser address")));
        address.setToolTip(Some(&NSString::from_str("Enter a website address (⌘L)")));
        address
    }
}

fn bind(control: &NSControl, target: Option<&Delegate>, action: Sel) {
    // SAFETY: the Session retains its delegate while it is assigned as the
    // controls' non-owning target and clears targets on detach.
    unsafe {
        control.setTarget(target.map(|delegate| delegate as &AnyObject));
        control.setAction(target.map(|_| action));
    }
}

fn button(mtm: MainThreadMarker, title: &str) -> Retained<NSButton> {
    // SAFETY: new main-thread control, with actions assigned later.
    unsafe {
        let title = NSString::from_str(title);
        let button = NSButton::buttonWithTitle_target_action(&title, None, None, mtm);
        button.setAccessibilityLabel(Some(&title));
        button.setToolTip(Some(&title));
        button
    }
}

pub(super) fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
