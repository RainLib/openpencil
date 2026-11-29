//! AppKit attachment, keyboard ownership and teardown. The raw handle is
//! borrowed once from the already-running editor window on the main thread.

mod controls;
mod delegate;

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
use objc2_foundation::{MainThreadMarker, NSError, NSHTTPURLResponse, NSString, NSURL};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};
use op_editor_core::browser_layer::BrowserSource;
use std::{ptr, ptr::NonNull, rc::Rc};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

use super::{policy::NavigationPolicy, BrowserPresentationError as Error};
use controls::{BrowserView, PresentationView, Toolbar};
use delegate::Delegate;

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

pub(super) struct Session {
    attachment: Attachment,
    panel: Retained<PresentationView>,
    web: Retained<BrowserView>,
    delegate: Retained<Delegate>,
    monitor: Option<Retained<AnyObject>>,
    _guard: Rc<GuardCompilation>,
}

impl Session {
    pub(super) fn open(
        window: &Window,
        source: &BrowserSource,
        policy: NavigationPolicy,
        exit: impl Fn() + 'static,
    ) -> Result<Self, Error> {
        let (mtm, attachment) = attachment(window)?;
        // SAFETY: the window and the AppKit application are on this thread.
        if unsafe {
            NSApplication::sharedApplication(mtm)
                .modalWindow()
                .is_some()
                || attachment.window.attachedSheet().is_some()
        } {
            return Err(Error::WindowUnavailable);
        }
        let first_address = policy.address(source.url())?;
        let rules = Rc::new(GuardCompilation::prepare(&policy)?);
        let panel = PresentationView::new(mtm, attachment.stage.bounds());
        let web = BrowserView::new(mtm, panel.bounds());
        let toolbar = Toolbar::new(mtm, panel.bounds(), first_address.as_str());
        let delegate = Delegate::new(mtm, &web, toolbar, policy, exit);
        let monitor = install_keys(&attachment.window, &delegate)?;

        delegate.attach(&panel, &web);
        // SAFETY: AppKit retains the child. It autoresizes in the existing
        // casement view's bounds without moving or replacing the GL surface.
        unsafe {
            attachment.stage.addSubview_positioned_relativeTo(
                &panel,
                NSWindowOrderingMode::NSWindowAbove,
                None,
            );
            web.unregisterDraggedTypes();
            attachment.window.recalculateKeyViewLoop();
        }
        rules.compile(&delegate, first_address);
        Ok(Self {
            attachment,
            panel,
            web,
            delegate,
            monitor: Some(monitor),
            _guard: rules,
        })
    }

    pub(super) fn focus(&self) {
        self.attachment.window.makeFirstResponder(Some(&self.web));
    }

    pub(super) fn close(mut self, restore_focus: bool) {
        self.dispose(restore_focus);
    }

    fn dispose(&mut self, restore_focus: bool) {
        let Some(monitor) = self.monitor.take() else {
            return;
        };
        // SAFETY: This is the original AppKit monitor token and it is only
        // removed once. Keep the delegate alive until KVO/weak targets detach.
        unsafe { NSEvent::removeMonitor(&monitor) };
        self.delegate.detach(&self.web);
        // SAFETY: both views are retained by this session on the main thread.
        unsafe {
            self.panel.removeFromSuperview();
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
}

impl Drop for Session {
    fn drop(&mut self) {
        self.dispose(false);
    }
}

fn install_keys(window: &NSWindow, delegate: &Delegate) -> Result<Retained<AnyObject>, Error> {
    let window = Weak::new(window);
    let delegate = Weak::new(delegate);
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
        let Some(mtm) = MainThreadMarker::new() else {
            return event.as_ptr();
        };
        let (Some(window), Some(delegate)) = (window.load(), delegate.load()) else {
            return event.as_ptr();
        };
        // SAFETY: AppKit passes a live key-down NSEvent to a local monitor
        // on the main thread. Return it untouched unless it is our shortcut.
        unsafe {
            let key = event.as_ref();
            if !key.window(mtm).is_some_and(|w| ptr::eq(&*w, &*window))
                || window.attachedSheet().is_some()
            {
                return event.as_ptr();
            }
            let mods = key.modifierFlags()
                & (NSEventModifierFlags::NSEventModifierFlagCommand
                    | NSEventModifierFlags::NSEventModifierFlagControl
                    | NSEventModifierFlags::NSEventModifierFlagOption
                    | NSEventModifierFlags::NSEventModifierFlagShift);
            if mods.is_empty() && key.keyCode() == 53 {
                delegate.request_exit();
                return ptr::null_mut();
            }
            if mods == NSEventModifierFlags::NSEventModifierFlagCommand
                && key
                    .charactersIgnoringModifiers()
                    .is_some_and(|value| value.to_string() == "l")
            {
                delegate.select_address();
                return ptr::null_mut();
            }
        }
        event.as_ptr()
    });
    // SAFETY: the escaping block owns weak references only. AppKit copies it,
    // and Session keeps the token needed to unregister it before teardown.
    unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler) }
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

    fn compile(self: &Rc<Self>, delegate: &Delegate, initial: url::Url) {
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
            delegate.policy_compiled(list, &initial);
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
