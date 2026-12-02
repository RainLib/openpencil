//! Wake once when a top-bar tooltip becomes visible. Normal hover/tween
//! paints and the expiry paint all belong to the editor's frame coalescer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::{closure::Closure, JsCast};

use crate::repaint_ctx::RepaintContext;

#[derive(Default)]
pub(crate) struct Wake(Rc<Cell<Option<u64>>>);

impl Wake {
    pub(crate) fn ensure<C: RepaintContext + 'static>(&self, inner: &Rc<RefCell<C>>) {
        let Ok(context) = inner.try_borrow() else {
            return;
        };
        let Some(due) = context.host().top_bar_tooltip_wake_deadline_ms() else {
            self.0.set(None);
            return;
        };
        if self.0.get() == Some(due) || due <= crate::listener::now_ms_perf() {
            return;
        }
        self.0.set(Some(due));
        arm(&self.0, inner, due);
    }
}

fn arm<C: RepaintContext + 'static>(
    pending: &Rc<Cell<Option<u64>>>,
    inner: &Rc<RefCell<C>>,
    due: u64,
) {
    let Some(window) = web_sys::window() else {
        pending.set(None);
        return;
    };
    let token = Rc::downgrade(pending);
    let mount = Rc::downgrade(inner);
    let cb = Closure::once_into_js(move || {
        let Some(active) = token.upgrade().filter(|active| active.get() == Some(due)) else {
            return;
        };
        let Some(context) = mount.upgrade() else {
            active.set(None);
            return;
        };
        let Ok(borrowed) = context.try_borrow() else {
            arm(&active, &context, due);
            return;
        };
        if borrowed.host().top_bar_tooltip_wake_deadline_ms() != Some(due) {
            // Left the row, switched visits, opened a suppressing menu, or
            // entered Deck. An old timeout must not wake that new surface.
            active.set(None);
        } else if crate::listener::now_ms_perf() < due {
            arm(&active, &context, due);
        } else {
            active.set(None);
            crate::repaint_coalescer::request();
        }
    });
    let delay = due
        .saturating_sub(crate::listener::now_ms_perf())
        .clamp(1, i32::MAX as u64) as i32;
    if window
        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), delay)
        .is_err()
    {
        pending.set(None);
    }
}
