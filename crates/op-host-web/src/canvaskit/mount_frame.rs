//! Install the per-frame CanvasKit repaint and ready-asset drains.

use std::{cell::RefCell, rc::Rc};

use super::inner::CkInner;

pub(super) fn install(inner: &Rc<RefCell<CkInner>>) {
    // Route every input-driven repaint through one rAF (see `repaint_coalescer`):
    // the paint closure borrows the shell and re-arms if it is momentarily
    // borrowed when the frame fires. Installed AFTER the synchronous first frame
    // (so it stays the first paint) and before the DOM listeners below, which
    // are the only callers of `request()`.
    {
        let inner_for_paint = inner.clone();
        crate::repaint_coalescer::install(Rc::new(move || {
            if let Ok(mut b) = inner_for_paint.try_borrow_mut() {
                // Advance the clock on the FRAME, not only on DOM events.
                // Animations are driven by `now_ms`, and a self-sustaining
                // animation repaints without any input: leaving the clock
                // frozen here makes `is_active(now_ms)` answer `true`
                // forever, so the frame loop spins at the refresh rate and
                // the animation never actually progresses. The desktop host
                // sets the clock once per frame for the same reason.
                b.host.set_clocks(
                    crate::listener::now_ms_perf(),
                    crate::listener::now_unix_secs(),
                );
                b.repaint();
                let daemon_bound = b.daemon_bound();
                drop(b);
                if daemon_bound {
                    // Canvas, keyboard, and mirrored controls all reach this drain.
                    crate::web_svg_generation::drain(&inner_for_paint);
                    #[cfg(target_arch = "wasm32")]
                    crate::web_shader_catalog::drain_source(&inner_for_paint);
                    #[cfg(target_arch = "wasm32")]
                    crate::web_shader_effect_source::drain(&inner_for_paint);
                    #[cfg(target_arch = "wasm32")]
                    crate::web_shader_effect_image::drain(&inner_for_paint);
                    crate::web_fonts::drain_font_requests(&inner_for_paint);
                } else {
                    pump_bundled_comments(&inner_for_paint);
                }
                crate::bundled_fonts_web::drain_pending_apply(&inner_for_paint);
                crate::web_fonts::drain_missing_fonts_detection(&inner_for_paint);
            } else {
                crate::repaint_coalescer::request();
            }
        }));
    }
}

pub(super) fn pump_bundled_comments(inner: &Rc<RefCell<CkInner>>) {
    let operation = {
        let Ok(mut b) = inner.try_borrow_mut() else {
            return;
        };
        let CkInner {
            host,
            bundled_comments,
            ..
        } = &mut *b;
        bundled_comments
            .as_mut()
            .and_then(|binding| binding.next(host.editor_state_mut()))
    };
    let Some(operation) = operation else { return };
    let inner = Rc::downgrade(inner);
    wasm_bindgen_futures::spawn_local(async move {
        let completion = operation.run().await;
        let Some(inner) = inner.upgrade() else { return };
        let mut b = inner.borrow_mut();
        let CkInner {
            host,
            bundled_comments,
            ..
        } = &mut *b;
        if let Some(binding) = bundled_comments.as_mut() {
            binding.finish(host.editor_state_mut(), completion);
            host.mark_editor_state_dirty();
            crate::repaint_coalescer::request();
        }
    });
}
