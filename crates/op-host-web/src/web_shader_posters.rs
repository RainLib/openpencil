//! Visible-only public stills. No authored URL enters this transport.

use std::{cell::RefCell, collections::HashSet};

use op_editor_ui::image_runtime::{
    cached_bytes_for, store_remote_image_bytes, valid_shader_poster, SHADER_POSTER_MAX_BYTES,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/shader_poster_fetch.js")]
extern "C" {
    #[wasm_bindgen(js_name = fetchShaderPoster, catch)]
    async fn fetch_shader_poster(url: &str, limit: usize) -> Result<js_sys::Uint8Array, JsValue>;
}

#[derive(Default)]
struct Requests {
    active: usize,
    // Successful bytes live in the LRU image cache. A failed poster stays a
    // placeholder instead of launching a request on every paint.
    running_or_failed: HashSet<u64>,
}

thread_local! {
    static REQUESTS: RefCell<Requests> = RefCell::new(Requests::default());
}

pub(crate) fn fetch_shader_posters(posters: impl Iterator<Item = (u64, String)>) {
    for (id, url) in posters {
        if REQUESTS.with(|r| r.borrow().active >= 4) {
            break;
        }
        if cached_bytes_for(id).is_some() || !op_editor_core::pen_shader_catalog::is_still_url(&url)
        {
            continue;
        }
        if !REQUESTS.with(|requests| {
            let mut requests = requests.borrow_mut();
            if !requests.running_or_failed.insert(id) {
                return false;
            }
            requests.active += 1;
            true
        }) {
            continue;
        }
        wasm_bindgen_futures::spawn_local(async move {
            let bytes = fetch_shader_poster(&url, SHADER_POSTER_MAX_BYTES)
                .await
                .ok()
                .map(|bytes| bytes.to_vec())
                .filter(|bytes| valid_shader_poster(bytes));
            REQUESTS.with(|requests| {
                let mut requests = requests.borrow_mut();
                requests.active -= 1;
                if bytes.is_some() {
                    requests.running_or_failed.remove(&id);
                }
            });
            if let Some(bytes) = bytes {
                store_remote_image_bytes(id, bytes);
            }
            // Also advance the visible candidates after a network failure.
            crate::repaint_coalescer::request();
        });
    }
}
