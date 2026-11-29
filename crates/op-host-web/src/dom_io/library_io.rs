//! A library can paste into local text fields but cannot ingest a document.

use super::{add_listener, InnerRc, JsValue, Listener, RepaintContext};

pub(super) fn register<C: RepaintContext + 'static>(
    inner: &InnerRc<C>,
    window: &web_sys::EventTarget,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    let inner = inner.clone();
    add_listener::<web_sys::ClipboardEvent, _, _>(window, "paste", listeners, move |evt| {
        let Ok(mut b) = inner.try_borrow_mut() else {
            return;
        };
        if !b.host().input_active() {
            return;
        }
        evt.prevent_default();
        let text = evt
            .clipboard_data()
            .and_then(|data| data.get_data("text/plain").ok());
        if text.is_some_and(|text| b.host_mut().apply_clipboard_text(&text)) {
            let _ = b.repaint();
        }
    })?;
    // Prevent the browser from navigating this tab to a dropped archive.
    for event in ["dragover", "drop"] {
        add_listener::<web_sys::DragEvent, _, _>(window, event, listeners, |evt| {
            evt.prevent_default()
        })?;
    }
    Ok(())
}
