//! An ephemeral, main-frame element picker in a private WebKit content world.
//! The page never receives a native message handler or an import callable.

use block2::RcBlock;
use objc2::{
    msg_send,
    rc::{Retained, Weak},
    runtime::AnyObject,
    ClassType,
};
use objc2_foundation::{MainThreadMarker, NSDictionary, NSError, NSString};
use objc2_web_kit::{WKContentWorld, WKWebView};
use std::cell::{Cell, RefCell};

use super::delegate::Delegate;
use super::BrowserAction;

#[path = "picker_context.rs"]
pub(super) mod context;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PickState {
    #[default]
    Idle,
    Selecting,
    Selected,
}

#[derive(Default)]
pub(super) struct Picker {
    token: Cell<u64>,
    state: Cell<PickState>,
    capture_lease: Cell<u64>,
    context: RefCell<Option<context::Snapshot>>,
}

impl Picker {
    pub(super) fn state(&self) -> PickState {
        self.state.get()
    }

    pub(super) fn reset(&self) {
        self.token.update(|token| token.wrapping_add(1));
        self.state.set(PickState::Idle);
        self.context.borrow_mut().take();
    }

    pub(super) fn token(&self) -> u64 {
        self.token.get()
    }

    pub(super) fn context(
        &self,
    ) -> Option<(u64, Option<op_editor_core::chat::BrowserElementReference>)> {
        let context = self.context.borrow();
        let current = context.as_ref()?;
        Some((current.revision, current.element.clone()))
    }
}

#[derive(Clone, Copy)]
struct Attempt {
    token: u64,
    page: u64,
}

impl Attempt {
    fn matches(self, delegate: &Delegate, state: PickState) -> bool {
        delegate.page_epoch() == self.page
            && delegate.picker().token.get() == self.token
            && delegate.picker().state() == state
    }
}

pub(super) fn world() -> Retained<WKContentWorld> {
    // SAFETY: callers are the main-thread session and capability is checked.
    unsafe { WKContentWorld::worldWithName(&NSString::from_str("OpenPencil Browser Capture")) }
}

pub(super) fn start(delegate: &Delegate, web: &WKWebView) {
    let picker = delegate.picker();
    picker.reset();
    let attempt = Attempt {
        token: picker.token.get(),
        page: delegate.page_epoch(),
    };
    picker.state.set(PickState::Selecting);
    delegate.send(BrowserAction::PickerStarted(attempt.token));
    let inline = delegate.mode() == Some(super::Mode::Canvas);
    let delegate = Weak::new(delegate);
    let guest = Weak::new(web);
    let completed = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
        if MainThreadMarker::new().is_none() {
            return;
        }
        let Some(delegate) = delegate.load() else {
            return;
        };
        if !attempt.matches(&delegate, PickState::Selecting) {
            return;
        }
        // SAFETY: WebKit owns the completion value for this callback.
        let picked = error.is_null() && unsafe { string(value) }.is_some_and(|s| s == "picked");
        delegate.picker().state.set(if picked {
            PickState::Selected
        } else {
            PickState::Idle
        });
        delegate.status(if picked {
            "Element selected."
        } else {
            "No element selected."
        });
        delegate.sync_sidebar_controls();
        if let Some(web) = guest.load() {
            if picked {
                watch_end(&delegate, &web, attempt);
                context::watch(&delegate, &web, attempt, 0);
            } else if !error.is_null() {
                cancel(&web);
            }
        }
    });
    let argument =
        |value: &str| Retained::into_super(Retained::into_super(NSString::from_str(value)));
    let arguments = NSDictionary::<NSString, AnyObject>::from_id_slice(
        &[
            &*NSString::from_str("generation"),
            &*NSString::from_str("stylesheet"),
            &*NSString::from_str("inlineMode"),
        ],
        &[
            argument(&attempt.token.to_string()),
            argument(include_str!("element_inspector.css")),
            argument(if inline { "1" } else { "0" }),
        ],
    );
    // SAFETY: a trusted host action runs a fixed script in an isolated
    // main-frame world. It resolves once picked or explicitly cancelled.
    unsafe {
        web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(include_str!("element_picker.js")),
            Some(&arguments),
            None,
            &world(),
            Some(&completed),
        );
    }
}

fn watch_end(delegate: &Delegate, web: &WKWebView, attempt: Attempt) {
    let delegate = Weak::new(delegate);
    let completed = RcBlock::new(move |_: *mut AnyObject, error: *mut NSError| {
        if MainThreadMarker::new().is_none() || !error.is_null() {
            return;
        }
        if let Some(delegate) = delegate
            .load()
            .filter(|delegate| attempt.matches(delegate, PickState::Selected))
        {
            delegate.clear_pick();
            delegate.status("");
        }
    });
    // The already-resolved promise is also safe if the guest handled Escape
    // between the first-pick callback and this evaluation.
    let script = format!(
        "const pick = globalThis.__openPencilPick;
         if (pick?.generation === \"{}\") await pick.ended;
         return 'ended';",
        attempt.token
    );
    // SAFETY: numeric host generation only, evaluated in the private world.
    unsafe {
        web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&script),
            None,
            None,
            &world(),
            Some(&completed),
        );
    }
}

pub(super) fn cancel(web: &WKWebView) {
    // SAFETY: only our isolated world can set the object cancelled here.
    unsafe {
        web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str("globalThis.__openPencilPick?.cancel()"),
            None,
            &world(),
            None,
        );
    }
}

/// Keeps the inspector detached through a capture's WebKit completion.
pub(super) struct CaptureOverlay {
    guest: Weak<WKWebView>,
    token: u64,
    lease: u64,
}

impl Drop for CaptureOverlay {
    fn drop(&mut self) {
        if let Some(web) = self.guest.load() {
            let script = capture_overlay_script(self.token, self.lease, "restoreAfterCapture");
            // SAFETY: drop is main-thread-only (the guest is a WKWebView), and
            // the script will not modify a newer picker or a new document.
            unsafe {
                web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(&script),
                    None,
                    &world(),
                    None,
                );
            }
        }
    }
}

/// Call before a selected editable or raster capture. Launch WebKit capture
/// only once `ready` supplies the guard, and retain it until WebKit completes.
/// `None` means the pick changed, disappeared, or could not be hidden.
#[allow(dead_code)] // Capture owner wires this at the selected dispatch boundary.
pub(super) fn hide_for_capture(
    delegate: &Delegate,
    web: &WKWebView,
    ready: impl FnOnce(Option<CaptureOverlay>) + 'static,
) {
    let picker = delegate.picker();
    let attempt = Attempt {
        token: picker.token.get(),
        page: delegate.page_epoch(),
    };
    if !attempt.matches(delegate, PickState::Selected) {
        ready(None);
        return;
    }
    let lease = picker.capture_lease.get().wrapping_add(1);
    picker.capture_lease.set(lease);
    let script = capture_overlay_script(attempt.token, lease, "hideForCapture");
    let overlay = CaptureOverlay {
        guest: Weak::new(web),
        token: attempt.token,
        lease,
    };
    let delegate = Weak::new(delegate);
    let ready = RefCell::new(Some((ready, overlay)));
    let completed = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
        if MainThreadMarker::new().is_none() {
            return;
        }
        let Some((ready, overlay)) = ready.borrow_mut().take() else {
            return;
        };
        let current = delegate
            .load()
            .is_some_and(|delegate| attempt.matches(&delegate, PickState::Selected));
        // SAFETY: the completion value belongs to WebKit for this call.
        let hidden = error.is_null() && unsafe { string(value) }.is_some_and(|s| s == "hidden");
        ready((current && hidden).then_some(overlay));
    });
    // SAFETY: this constant-shaped script receives only host counters.
    unsafe {
        web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&script),
            None,
            &world(),
            Some(&completed),
        );
    }
}

fn capture_overlay_script(token: u64, lease: u64, action: &str) -> String {
    format!(
        "(() => {{ const pick = globalThis.__openPencilPick;
            return pick?.generation === \"{token}\" ? pick.{action}(\"{lease}\") : null; }})()"
    )
}

/// WebKit retains the argument only for the Objective-C completion.
pub(super) unsafe fn string(value: *mut AnyObject) -> Option<String> {
    let value = unsafe { value.as_ref() }?;
    let is_string: bool = unsafe { msg_send![value, isKindOfClass: NSString::class()] };
    if !is_string {
        return None;
    }
    Some(unsafe { &*(std::ptr::from_ref(value).cast::<NSString>()) }.to_string())
}
