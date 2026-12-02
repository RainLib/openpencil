//! Clipboard receipts wake the canvas only after the browser commits a write.

use std::{cell::Cell, rc::Rc};

use js_sys::{Function, Promise, Reflect};
use op_editor_core::editor_ui_state::editor_menus::CopyAsFormat;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use wasm_bindgen_futures::{spawn_local, JsFuture};

pub(crate) type Receipt = Rc<dyn Fn(u64, CopyAsFormat)>;

pub(crate) fn write_text(text: &str) -> Result<Promise, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("No browser clipboard"))?;
    let clipboard = Reflect::get(&window.navigator(), &"clipboard".into())?;
    let write: Function = Reflect::get(&clipboard, &"writeText".into())?.dyn_into()?;
    write
        .call1(&clipboard, &JsValue::from_str(text))?
        .dyn_into()
}

pub(crate) fn watch(promise: Promise, receipt: Option<Receipt>, epoch: u64, format: CopyAsFormat) {
    spawn_local(async move {
        match JsFuture::from(promise).await {
            Ok(_) => {
                if let Some(receipt) = receipt {
                    receipt(epoch, format);
                }
            }
            Err(reason) => failure(&reason),
        }
    });
}

pub(crate) fn failure(reason: &JsValue) {
    web_sys::console::warn_2(&"Copy as clipboard write failed".into(), reason);
}

/// Animate with the existing rAF coalescer. A settled notice costs a
/// single one-shot expiration wake, not four seconds of idle paints.
#[derive(Default)]
pub(crate) struct Wake(Rc<Cell<Option<u64>>>);

impl Wake {
    pub(crate) fn schedule(&self, now: u64, deadline: Option<u64>) {
        let Some(deadline) = deadline else {
            self.0.set(None);
            return;
        };
        if deadline <= now.saturating_add(16) {
            crate::repaint_coalescer::request();
        } else if self.0.get().is_none_or(|pending| pending > deadline) {
            let Some(window) = web_sys::window() else {
                return;
            };
            let weak = Rc::downgrade(&self.0);
            let cb = Closure::once_into_js(move || {
                if let Some(wake) = weak.upgrade().filter(|wake| wake.get() == Some(deadline)) {
                    wake.set(None);
                    crate::repaint_coalescer::request();
                }
            });
            if window
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.unchecked_ref(),
                    deadline.saturating_sub(now) as i32,
                )
                .is_ok()
            {
                self.0.set(Some(deadline));
            }
        }
    }
}
