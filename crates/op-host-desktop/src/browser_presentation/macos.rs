//! AppKit attachment, keyboard ownership and teardown. The raw handle is
//! borrowed once from the already-running editor window on the main thread.

mod canvas_second_press;
mod canvas_view;
mod capture;
mod controls;
mod delegate;
mod font_capture;
mod picker;

use block2::RcBlock;
use objc2::{
    rc::{Retained, Weak},
    runtime::{AnyClass, AnyObject},
    sel, ClassType,
};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSView, NSWindow,
    NSWindowOrderingMode,
};
use objc2_foundation::{
    MainThreadMarker, NSError, NSHTTPURLResponse, NSObjectProtocol, NSPoint, NSRect, NSString,
    NSURL,
};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};
use std::{cell::Cell, ptr, ptr::NonNull, rc::Rc};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

use super::{
    policy::NavigationPolicy,
    sidebar_layout::{width_after_divider_drag, Partition, Preview, DIVIDER_GAP, GUTTER},
    BrowserAction, BrowserPresentationError as Error, CaptureKind, Mode,
};
use canvas_second_press::{Route, SecondPress};
pub(super) use canvas_view::{CanvasSurface, Placement};
use controls::{rect, BrowserView, CanvasPane, PresentationView, Toolbar};
use delegate::Delegate;

pub(super) use capture::{CaptureData, CaptureError};
pub(super) use font_capture::CaptureFonts;
mod window_dock;
pub(super) use window_dock::WindowDock;

struct Attachment {
    stage: Retained<NSView>,
    window: Retained<NSWindow>,
}

fn attachment(window: &Window) -> Result<(MainThreadMarker, Attachment), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::WindowUnavailable)?;
    // Keep the binary's older Intel deployment target. Do not mount an
    // unguarded view or send unavailable selectors on those systems.
    if AnyClass::get("WKContentRuleListStore").is_none()
        || NSHTTPURLResponse::class()
            .instance_method(sel!(valueForHTTPHeaderField:))
            .is_none()
    {
        return Err(Error::UnsupportedWebKit);
    }
    let handle = window
        .window_handle()
        .map_err(|_| Error::WindowUnavailable)?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return Err(Error::WindowUnavailable);
    };
    // SAFETY: casement owns this live NSView for the duration of the window
    // handle borrow. AppKit access and the returned ownership stay main-thread.
    let stage = unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }
        .ok_or(Error::WindowUnavailable)?;
    let window = stage.window().ok_or(Error::WindowUnavailable)?;
    Ok((mtm, Attachment { stage, window }))
}

pub(super) fn available(window: &Window) -> bool {
    attachment(window).is_ok()
}

pub(super) fn sidebar_available(window: &Window) -> bool {
    available(window)
        && capture_selectors()
            .into_iter()
            .all(|selector| WKWebView::class().instance_method(selector).is_some())
}

fn capture_selectors() -> [objc2::runtime::Sel; 5] {
    [
        sel!(setPageZoom:),
        sel!(callAsyncJavaScript:arguments:inFrame:inContentWorld:completionHandler:),
        sel!(evaluateJavaScript:inFrame:inContentWorld:completionHandler:),
        sel!(takeSnapshotWithConfiguration:completionHandler:),
        sel!(createPDFWithConfiguration:completionHandler:),
    ]
}

fn capture_supported(web: &WKWebView) -> bool {
    capture_selectors()
        .into_iter()
        .all(|selector| web.respondsToSelector(selector))
}

pub(super) struct Session {
    attachment: Attachment,
    native: Option<Mount>,
    web: Retained<BrowserView>,
    delegate: Retained<Delegate>,
    _guard: Rc<GuardCompilation>,
}

struct Mount {
    panel: Retained<PresentationView>,
    content: Option<CanvasPane>,
    monitor: Retained<AnyObject>,
    second_press: Rc<SecondPress>,
    mode: Mode,
}

impl Session {
    pub(super) fn new(
        window: &Window,
        source: Option<&str>,
        policy: NavigationPolicy,
        preview: Preview,
        emit: impl Fn(Mode, BrowserAction) + 'static,
    ) -> Result<Self, Error> {
        let (mtm, attachment) = attachment(window)?;
        let first_address = source.map(|source| policy.address(source)).transpose()?;
        let rules = Rc::new(GuardCompilation::prepare(&policy)?);
        let web = BrowserView::new(mtm);
        let delegate = Delegate::new(mtm, &web, policy, first_address, preview, emit);
        delegate.install(&web);
        // SAFETY: this disables native file drops on the browser itself.
        unsafe { web.unregisterDraggedTypes() };
        rules.compile(&delegate);
        Ok(Self {
            attachment,
            native: None,
            web,
            delegate,
            _guard: rules,
        })
    }

    pub(super) fn modal_is_open(&self) -> bool {
        let Some(mtm) = MainThreadMarker::new() else {
            return true;
        };
        // SAFETY: the window and AppKit application are on this thread.
        unsafe {
            NSApplication::sharedApplication(mtm)
                .modalWindow()
                .is_some()
                || self.attachment.window.attachedSheet().is_some()
        }
    }

    pub(super) fn mount(&mut self, placement: Placement, handoff: bool) -> Result<(), Error> {
        let mode = placement.mode();
        let mtm = MainThreadMarker::new().ok_or(Error::WindowUnavailable)?;
        if self.modal_is_open() {
            return Err(Error::WindowUnavailable);
        }
        if self
            .native
            .as_ref()
            .is_some_and(|native| native.mode == mode)
        {
            self.layout(placement);
            return Ok(());
        }
        self.unmount(false);
        let panel = PresentationView::new(mtm, self.panel_frame(&placement), mode);
        match mode {
            Mode::Sidebar => panel.set_corner_radius(20.0),
            Mode::Canvas => panel.set_corner_radius(0.0),
            Mode::Present => {}
        }
        let second_press = Rc::<SecondPress>::default();
        let monitor = install_events(
            &self.attachment,
            &self.delegate,
            &panel,
            mode,
            second_press.clone(),
        )?;
        let toolbar = Toolbar::new(mtm, mode, handoff);
        // SAFETY: these children belong to the existing editor NSWindow.
        let content = (mode == Mode::Canvas).then(|| CanvasPane::new(mtm, &panel, &self.web));
        unsafe {
            if content.is_none() {
                panel.addSubview(&self.web);
            }
            self.attachment.stage.addSubview_positioned_relativeTo(
                &panel,
                NSWindowOrderingMode::NSWindowAbove,
                None,
            );
        }
        self.delegate.mount(&panel, mode, toolbar);
        unsafe { self.attachment.window.recalculateKeyViewLoop() };
        self.native = Some(Mount {
            panel,
            content,
            monitor,
            second_press,
            mode,
        });
        self.layout(placement);
        Ok(())
    }

    pub(super) fn layout(&self, placement: Placement) {
        let Some(native) = self.native.as_ref() else {
            return;
        };
        let frame = self.panel_frame(&placement);
        // SAFETY: the retained main-thread panel is still a child of stage.
        unsafe {
            if native.panel.frame() != frame {
                native.panel.setFrame(frame);
            }
        }
        match placement {
            Placement::Canvas(surface) => {
                if !surface.live {
                    native.second_press.clear();
                }
                native.panel.set_canvas_live(surface.live);
                native.panel.apply_canvas_mask(&surface);
                if let Some(content) = &native.content {
                    self.delegate
                        .layout_with_content(native.panel.bounds(), Some(content.layout(surface)));
                }
            }
            other => {
                if let Some(toolbar) = self.delegate.toolbar() {
                    toolbar.set_sidebar_expanded(
                        matches!(other, Placement::Sidebar(split) if split.expanded),
                    );
                }
                self.delegate.layout(native.panel.bounds());
            }
        }
    }

    fn panel_frame(&self, placement: &Placement) -> NSRect {
        let bounds = self.attachment.stage.bounds();
        match placement {
            Placement::Present => bounds,
            Placement::Canvas(surface) => {
                canvas_view::panel_frame(bounds, self.attachment.stage.isFlipped(), surface.frame)
            }
            Placement::Sidebar(split) => {
                let bottom = f64::from(GUTTER);
                let top = f64::from(split.browser_top());
                let y = if self.attachment.stage.isFlipped() {
                    top
                } else {
                    bottom
                };
                rect(
                    bounds.origin.x + f64::from(split.browser_x()),
                    bounds.origin.y + y,
                    f64::from(split.browser),
                    (bounds.size.height - top - bottom).max(0.0),
                )
            }
        }
    }

    pub(super) fn mounted(&self) -> bool {
        self.native.is_some()
    }

    pub(super) fn canvas_live(&self) -> bool {
        self.native.as_ref().is_some_and(|native| {
            native.mode == Mode::Canvas && native.panel.accepts_canvas_input()
        })
    }

    pub(super) fn arm_canvas_second_press(
        &self,
        point: op_editor_core::Point2D,
        deadline: std::time::Instant,
    ) {
        let Some(native) = self.native.as_ref().filter(|_| self.canvas_live()) else {
            return;
        };
        let stage = &self.attachment.stage;
        let bounds = stage.bounds();
        let y = if stage.isFlipped() {
            f64::from(point.y)
        } else {
            bounds.size.height - f64::from(point.y)
        };
        // SAFETY: the main-thread attachment retains the stage and its window.
        let window_point = unsafe {
            stage.convertPoint_toView(
                NSPoint::new(bounds.origin.x + f64::from(point.x), bounds.origin.y + y),
                None,
            )
        };
        native.second_press.arm(
            op_editor_core::Point2D::new(window_point.x as f32, window_point.y as f32),
            deadline,
        );
    }

    pub(super) fn leave_canvas_interaction(&self) {
        if self.canvas_live() {
            if self.owns_focus() {
                self.focus_design();
            }
            self.delegate.leave_canvas_pick();
            self.delegate.set_capture_busy(false);
            self.delegate.status("");
        }
    }

    pub(super) fn focus(&self, address: bool) {
        if address {
            self.delegate.select_address();
        } else {
            self.attachment.window.makeFirstResponder(Some(&self.web));
        }
    }

    pub(super) fn focus_design(&self) {
        self.attachment
            .window
            .makeFirstResponder(Some(&self.attachment.stage));
    }

    pub(super) fn owns_focus(&self) -> bool {
        self.native.as_ref().is_some_and(|native| {
            native.panel.accepts_canvas_input()
                && owns_focus(&self.attachment.window, &native.panel, &self.delegate)
        })
    }

    pub(super) fn contains_pointer(&self) -> bool {
        let Some(native) = self.native.as_ref() else {
            return false;
        };
        if !native.panel.accepts_canvas_input() {
            return false;
        }
        // SAFETY: polling the mouse is needed for winit wheel/drop events that
        // do not carry a position, and works even with a stale cursor move.
        let point = unsafe { self.attachment.window.mouseLocationOutsideOfEventStream() };
        contains(&native.panel, point)
            || (native.mode == Mode::Sidebar
                && divider_offset(&self.attachment.stage, &native.panel, point).is_some())
    }

    pub(super) fn unmount(&mut self, restore_focus: bool) {
        let restore_focus = restore_focus && self.owns_focus();
        let Some(native) = self.native.take() else {
            return;
        };
        self.delegate.unmount();
        // SAFETY: remove the original local monitor exactly once, then remove
        // the child views. The WebView and its navigation delegate survive this.
        unsafe {
            NSEvent::removeMonitor(&native.monitor);
            self.web.removeFromSuperview();
            native.panel.removeFromSuperview();
            self.attachment.window.recalculateKeyViewLoop();
        }
        if restore_focus
            && self
                .attachment
                .stage
                .window()
                .is_some_and(|window| ptr::eq(&*window, &*self.attachment.window))
        {
            self.attachment
                .window
                .makeFirstResponder(Some(&self.attachment.stage));
        }
    }

    pub(super) fn capture(
        &self,
        kind: CaptureKind,
        done: impl Fn(Result<CaptureData, CaptureError>) + 'static,
    ) -> Option<u64> {
        capture::start(&self.delegate, kind, done)
    }

    pub(super) fn capture_current(&self, epoch: u64) -> bool {
        self.delegate.page_epoch() == epoch && self.delegate.capture_web().is_some()
    }

    pub(super) fn has_picker(&self, token: u64) -> bool {
        let picker = self.delegate.picker();
        self.mounted()
            && self.delegate.capture_web().is_some()
            && picker.state() != picker::PickState::Idle
            && picker.token() == token
    }

    pub(super) fn picker_page(&self) -> u64 {
        self.delegate.page_epoch()
    }

    pub(super) fn disarm_picker(&self, token: u64) {
        if self.delegate.picker().token() == token {
            self.delegate.clear_pick();
        }
    }

    pub(super) fn picker_revision(&self, token: u64) -> Option<u64> {
        self.has_picker(token)
            .then(|| self.delegate.picker().revision())
            .flatten()
    }

    pub(super) fn take_picker_context(
        &self,
        token: u64,
    ) -> Option<(u64, Vec<super::sidebar_chat_context::PickCommit>)> {
        self.has_picker(token)
            .then(|| self.delegate.picker().take_context())
            .flatten()
    }

    pub(super) fn status(&self, text: &str) {
        self.delegate.status(text);
    }

    pub(super) fn set_document_path(&self, path: Option<&std::path::Path>) {
        self.delegate.set_document_path(path);
    }

    pub(super) fn apply_authored_viewport(&self, preview: Preview) {
        self.delegate.apply_authored_viewport(preview);
    }

    pub(in crate::browser_presentation) fn set_capture_busy(&self, busy: bool) {
        self.delegate.set_capture_busy(busy);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.unmount(false);
        self.delegate.dispose(&self.web);
    }
}

fn owns_focus(window: &NSWindow, panel: &NSView, delegate: &Delegate) -> bool {
    let Some(responder) = window.firstResponder() else {
        return false;
    };
    // SAFETY: AppKit supplies live objects on the main thread. The address
    // field editor can be window-owned rather than a descendant of our view.
    unsafe {
        if delegate
            .toolbar()
            .and_then(|toolbar| toolbar.address.currentEditor())
            .is_some_and(|field| {
                std::ptr::from_ref(&*field).cast::<AnyObject>()
                    == std::ptr::from_ref(&*responder).cast()
            })
        {
            return true;
        }
        responder.isKindOfClass(NSView::class())
            && (&*(std::ptr::from_ref(&*responder).cast::<NSView>())).isDescendantOf(panel)
    }
}

fn contains(panel: &PresentationView, point: NSPoint) -> bool {
    let local = panel.convertPoint_fromView(point, None);
    let NSRect { origin, size } = panel.bounds();
    !panel.chrome_at(local)
        && local.x >= origin.x
        && local.x < origin.x + size.width
        && local.y >= origin.y
        && local.y < origin.y + size.height
}

fn divider_offset(stage: &NSView, panel: &NSView, point: NSPoint) -> Option<f64> {
    // The expanded Browser begins at the left gutter and has no divider.
    if panel.frame().origin.x <= stage.bounds().origin.x + f64::from(GUTTER) {
        return None;
    }
    let local = panel.convertPoint_fromView(point, None);
    let bounds = panel.bounds();
    let leading = local.x - bounds.origin.x;
    ((-f64::from(DIVIDER_GAP)..0.0).contains(&leading)
        && (bounds.origin.y..bounds.origin.y + bounds.size.height).contains(&local.y))
    .then_some(-leading)
}

fn install_events(
    attachment: &Attachment,
    delegate: &Delegate,
    panel: &PresentationView,
    mode: Mode,
    second_press: Rc<SecondPress>,
) -> Result<Retained<AnyObject>, Error> {
    let (window, stage) = (
        Weak::new(&*attachment.window),
        Weak::new(&*attachment.stage),
    );
    let (delegate, panel) = (Weak::new(delegate), Weak::new(panel));
    let dragging = Cell::new(None::<f64>);
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
        let Some(mtm) = MainThreadMarker::new() else {
            return event.as_ptr();
        };
        let (Some(window), Some(stage), Some(delegate), Some(panel)) =
            (window.load(), stage.load(), delegate.load(), panel.load())
        else {
            return event.as_ptr();
        };
        // SAFETY: AppKit passes a live NSEvent to a local monitor on the
        // main thread. Return it untouched unless it belongs to our controls.
        unsafe {
            let key = event.as_ref();
            if !key.window(mtm).is_some_and(|w| ptr::eq(&*w, &*window))
                || window.attachedSheet().is_some()
                || NSApplication::sharedApplication(mtm)
                    .modalWindow()
                    .is_some()
            {
                return event.as_ptr();
            }
            let mods = key.modifierFlags()
                & (NSEventModifierFlags::NSEventModifierFlagCommand
                    | NSEventModifierFlags::NSEventModifierFlagControl
                    | NSEventModifierFlags::NSEventModifierFlagOption
                    | NSEventModifierFlags::NSEventModifierFlagShift);
            if mode == Mode::Canvas {
                if !panel.accepts_canvas_input() {
                    return event.as_ptr();
                }
                use objc2_app_kit::NSEventType;
                if second_press.pending() && key.r#type() != NSEventType::KeyDown {
                    let position = key.locationInWindow();
                    let body = mods.is_empty() && contains(&panel, position);
                    let point = op_editor_core::Point2D::new(position.x as f32, position.y as f32);
                    match second_press.route(key.r#type(), point, std::time::Instant::now(), body) {
                        Route::Present => {
                            delegate.send(BrowserAction::PresentCanvas);
                            return ptr::null_mut();
                        }
                        Route::Consume => return ptr::null_mut(),
                        Route::Forward => {}
                    }
                }
                if key.r#type() == NSEventType::LeftMouseDown
                    && !contains(&panel, key.locationInWindow())
                    && owns_focus(&window, &panel, &delegate)
                {
                    window.makeFirstResponder(Some(&stage));
                }
                if key.r#type() != NSEventType::KeyDown || !owns_focus(&window, &panel, &delegate) {
                    return event.as_ptr();
                }
            } else if mode == Mode::Sidebar {
                let point = key.locationInWindow();
                use objc2_app_kit::NSEventType;
                match key.r#type() {
                    NSEventType::LeftMouseDown => {
                        if let Some(offset) = divider_offset(&stage, &panel, point) {
                            // Keep the grab offset so the split does not jump
                            // when a user catches either edge of the divider.
                            dragging.set(Some(offset));
                            if key.clickCount() == 2 {
                                delegate.send(BrowserAction::Resize(
                                    super::sidebar_layout::DEFAULT_WIDTH as u16,
                                ));
                            }
                            return ptr::null_mut();
                        }
                        if !contains(&panel, point) && owns_focus(&window, &panel, &delegate) {
                            window.makeFirstResponder(Some(&stage));
                        }
                    }
                    NSEventType::LeftMouseDragged if dragging.get().is_some() => {
                        let bounds = stage.bounds();
                        let x = stage.convertPoint_fromView(point, None).x - bounds.origin.x;
                        let width = width_after_divider_drag(
                            bounds.size.width,
                            x,
                            dragging.get().unwrap_or_default(),
                        );
                        delegate.send(BrowserAction::Resize(width));
                        return ptr::null_mut();
                    }
                    NSEventType::LeftMouseUp if dragging.take().is_some() => {
                        return ptr::null_mut()
                    }
                    NSEventType::KeyDown
                        if owns_focus(&window, &panel, &delegate)
                            || (mods == NSEventModifierFlags::NSEventModifierFlagCommand
                                && key
                                    .charactersIgnoringModifiers()
                                    .is_some_and(|key| key.to_string() == "l")) => {}
                    _ => return event.as_ptr(),
                }
                if key.r#type() != NSEventType::KeyDown {
                    return event.as_ptr();
                }
            }
            if mode == Mode::Sidebar
                && matches!(key.keyCode(), 36 | 76)
                && delegate.picker().state() == picker::PickState::Selected
                && delegate
                    .toolbar()
                    .is_none_or(|t| t.address.currentEditor().is_none())
                && (mods.is_empty() || mods == NSEventModifierFlags::NSEventModifierFlagCommand)
            {
                if !key.isARepeat() {
                    delegate.send(BrowserAction::Capture(if mods.is_empty() {
                        CaptureKind::Editable
                    } else {
                        CaptureKind::Visible
                    }));
                }
                return ptr::null_mut();
            }
            if mods.is_empty() && key.keyCode() == 53 {
                let cleared = delegate.clear_pick();
                if mode == Mode::Canvas || !cleared {
                    delegate.send(BrowserAction::Close);
                } else {
                    delegate.status("");
                }
                return ptr::null_mut();
            }
            if mods == NSEventModifierFlags::NSEventModifierFlagCommand
                && key.charactersIgnoringModifiers().is_some_and(|value| {
                    let key = value.to_string();
                    delegate.handle_shortcut(&key)
                })
            {
                return ptr::null_mut();
            }
        }
        event.as_ptr()
    });
    let mouse = match mode {
        Mode::Sidebar => {
            NSEventMask::LeftMouseDown | NSEventMask::LeftMouseUp | NSEventMask::LeftMouseDragged
        }
        Mode::Canvas => {
            NSEventMask::LeftMouseDown
                | NSEventMask::LeftMouseUp
                | NSEventMask::LeftMouseDragged
                | NSEventMask::MouseMoved
        }
        Mode::Present => NSEventMask::empty(),
    };
    // SAFETY: AppKit copies this local monitor, which holds only weak
    // references. The mount retains the token needed to unregister it.
    unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            mouse | NSEventMask::KeyDown,
            &handler,
        )
    }
    .ok_or(Error::KeyboardUnavailable)
}

struct GuardCompilation {
    // A content rule list has on-disk compiled data, not browser data. Use an
    // independent scratch store and retain it through WebKit's completion.
    store: Retained<WKContentRuleListStore>,
    rules: Retained<NSString>,
    _scratch: tempfile::TempDir,
}

impl GuardCompilation {
    fn prepare(policy: &NavigationPolicy) -> Result<Self, Error> {
        let scratch = tempfile::Builder::new()
            .prefix("openpencil-browser-")
            .tempdir()
            .map_err(|_| Error::PolicyUnavailable)?;
        let path = scratch.path().to_str().ok_or(Error::PolicyUnavailable)?;
        // SAFETY: this URL names only the newly-created, app-owned rule
        // store. It is never passed as WebView content or read access.
        let store = unsafe {
            let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), true);
            WKContentRuleListStore::storeWithURL(Some(&url))
        }
        .ok_or(Error::PolicyUnavailable)?;
        Ok(Self {
            store,
            rules: NSString::from_str(&policy.content_rules()),
            _scratch: scratch,
        })
    }

    fn compile(self: &Rc<Self>, delegate: &Delegate) {
        let delegate = Weak::new(delegate);
        let guard = self.clone();
        let handler = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
            let _guard = &guard;
            if MainThreadMarker::new().is_none() {
                return;
            }
            let Some(delegate) = delegate.load() else {
                return;
            };
            // SAFETY: WebKit delivers the compiled result on the main
            // runloop and keeps it alive through the completion.
            let list = unsafe { list.as_ref() }.filter(|_| error.is_null());
            delegate.policy_compiled(list);
        });
        // SAFETY: WebKit copies the block. Its weak delegate may disappear
        // before completion, in which case no WebView is loaded or revived.
        unsafe {
            self.store
                .compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                    Some(&NSString::from_str("OpenPencil Browser boundary")),
                    Some(&self.rules),
                    Some(&handler),
                )
        };
    }
}
