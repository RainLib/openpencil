//! An ephemeral, main-frame element picker in a private WebKit content world.
//! The page never receives a native message handler or an import callable.

use block2::RcBlock;
use objc2::{msg_send, rc::Weak, runtime::AnyObject, ClassType};
use objc2_foundation::{MainThreadMarker, NSError, NSString};
use objc2_web_kit::{WKContentWorld, WKWebView};
use std::cell::Cell;

use super::delegate::Delegate;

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
}

impl Picker {
    pub(super) fn state(&self) -> PickState {
        self.state.get()
    }

    pub(super) fn reset(&self) {
        self.token.update(|token| token.wrapping_add(1));
        self.state.set(PickState::Idle);
    }
}

pub(super) fn world() -> objc2::rc::Retained<WKContentWorld> {
    // SAFETY: callers are the main-thread session and capability is checked.
    unsafe { WKContentWorld::worldWithName(&NSString::from_str("OpenPencil Browser Capture")) }
}

pub(super) fn start(delegate: &Delegate, web: &WKWebView) {
    let picker = delegate.picker();
    picker.reset();
    let token = picker.token.get();
    picker.state.set(PickState::Selecting);
    let delegate = Weak::new(delegate);
    let completed = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
        if MainThreadMarker::new().is_none() {
            return;
        }
        let Some(delegate) = delegate.load() else {
            return;
        };
        let picker = delegate.picker();
        if picker.token.get() != token || picker.state() != PickState::Selecting {
            return;
        }
        // SAFETY: WebKit owns the completion value for this callback.
        let picked = error.is_null() && unsafe { string(value) }.is_some_and(|s| s == "picked");
        picker.state.set(if picked {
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
    });
    // SAFETY: a trusted host action runs a fixed script in an isolated
    // main-frame world. It resolves once picked or explicitly cancelled.
    unsafe {
        web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(include_str!("element_picker.js")),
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
            &NSString::from_str(
                "globalThis.__openPencilPick?.cancel(); delete globalThis.__openPencilPick",
            ),
            None,
            &world(),
            None,
        );
    }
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
