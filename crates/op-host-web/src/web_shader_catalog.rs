//! CanvasKit transport for catalogue source, example JSON and property HTML.

use std::{cell::RefCell, rc::Rc};

use op_editor_core::{
    pen_glsl::MAX_SOURCE_BYTES,
    pen_shader_catalog_actions::{self as catalog, Assets, SourcePlan},
    EditorState,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

use crate::{listener::now_ms_perf, repaint_ctx::RepaintContext};

#[wasm_bindgen(module = "/src/shader_source_authoring.js")]
extern "C" {
    #[wasm_bindgen(js_name = awaitShaderCompiler)]
    async fn await_shader_compiler();
    #[wasm_bindgen(js_name = validateShaderSource)]
    fn validate_shader_source(source: &str) -> String;
    #[wasm_bindgen(js_name = fetchShaderCatalogAsset, catch)]
    async fn fetch_asset(url: &str, limit: usize) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = writeShaderCatalogFill, catch)]
    fn write_html(html: &str) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(js_name = mintShaderClipboardScope, catch)]
    fn mint_scope() -> Result<JsValue, JsValue>;
}

type Inner<C> = Rc<RefCell<C>>;

pub(crate) fn drain_source<C: RepaintContext + 'static>(inner: &Inner<C>) {
    let request = inner
        .try_borrow_mut()
        .ok()
        .and_then(|mut shell| catalog::take_source_request(shell.host_mut().editor_state_mut()));
    let Some(request) = request else {
        return;
    };
    let inner = inner.clone();
    spawn_local(async move {
        let result = match request.plan() {
            Ok(plan) => load(plan).await,
            Err(err) => Err(err),
        };
        if result.is_ok() {
            await_shader_compiler().await;
        }
        let Ok(mut shell) = inner.try_borrow_mut() else {
            return;
        };
        let state = shell.host_mut().editor_state_mut();
        let revision = state.document_revision();
        let handled = catalog::finish_source(
            state,
            request,
            result,
            now_ms_perf(),
            |sksl| {
                let message = validate_shader_source(sksl);
                match message.as_str() {
                    "" => Ok(()),
                    "pending" | "unavailable" => {
                        Err("The host Shader compiler is unavailable.".into())
                    }
                    _ => Err(message),
                }
            },
            op_pen_loader::load_catalog_shader_example,
        );
        if state.document_revision() != revision {
            shell.host_mut().mark_shader_source_changed();
        }
        if handled {
            let _ = shell.repaint();
        }
    });
}

async fn load(plan: SourcePlan) -> Result<Assets, String> {
    let glsl = read(&plan.glsl_url, MAX_SOURCE_BYTES).await?;
    let example = if let Some(url) = plan.example_url {
        Some(read(&url, catalog::MAX_EXAMPLE_BYTES).await?)
    } else {
        None
    };
    Ok(Assets { glsl, example })
}

async fn read(url: &str, limit: usize) -> Result<String, String> {
    fetch_asset(url, limit)
        .await
        .ok()
        .and_then(|value| value.as_string())
        .ok_or_else(|| "Shader catalogue resource could not be loaded.".into())
}

/// Call during the input event, before any promise or animation-frame drain.
pub(crate) fn submit_copy<C: RepaintContext + 'static>(inner: &Inner<C>, state: &mut EditorState) {
    let Some(request) = catalog::take_copy_request(state) else {
        return;
    };
    let submitted = catalog::copy_html(state, &request, || {
        let hex = mint_scope().ok()?.as_string()?;
        u128::from_str_radix(&hex, 16).ok()
    })
    .and_then(|html| write_html(&html).ok());
    let inner = inner.clone();
    spawn_local(async move {
        let written = match submitted {
            Some(promise) => JsFuture::from(promise).await.is_ok(),
            None => false,
        };
        if let Ok(mut shell) = inner.try_borrow_mut() {
            if catalog::finish_copy(
                shell.host_mut().editor_state_mut(),
                request,
                written,
                now_ms_perf(),
            ) {
                let _ = shell.repaint();
            }
        }
    });
}

pub(crate) fn paste<C: RepaintContext + 'static>(
    inner: &Inner<C>,
    evt: &web_sys::ClipboardEvent,
    html: &str,
) -> bool {
    // Consume only the distinct property envelope. Never invoke the generic
    // HTML importer behind it, even when another document supplied the URI.
    let handled = inner.try_borrow_mut().ok().is_some_and(|mut shell| {
        let state = shell.host_mut().editor_state_mut();
        if !catalog::paste_property(state, html, now_ms_perf()) {
            return false;
        }
        let _ = shell.repaint();
        true
    });
    if handled {
        evt.prevent_default();
        drain_source(inner);
    }
    handled
}
