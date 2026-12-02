//! Browser file/source broker. The shared card ticket, authoring validator
//! and transaction are checked again on return from each asynchronous read.

use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

use op_editor_core::{
    inner_shadow::{self as model, ShaderSourceFile, ShaderSourceKind, ShaderSourceRequest},
    pen_glsl::MAX_SOURCE_BYTES,
};

use crate::repaint_ctx::RepaintContext;

#[wasm_bindgen(module = "/src/shader_source_authoring.js")]
extern "C" {
    #[wasm_bindgen(js_name = awaitShaderCompiler)]
    async fn await_shader_compiler();
    #[wasm_bindgen(js_name = fetchShaderSource, catch)]
    async fn fetch_shader_source(url: &str, limit: usize) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = validateShaderSource)]
    fn validate_shader_source(source: &str) -> String;
}

type Inner<C> = Rc<RefCell<C>>;

pub(crate) fn drain<C: RepaintContext + 'static>(inner: &Inner<C>) {
    let request = inner.try_borrow_mut().ok().and_then(|mut shell| {
        model::take_shader_source_request(shell.host_mut().editor_state_mut())
    });
    let Some(request) = request else {
        return;
    };
    match &request.kind {
        ShaderSourceKind::File => pick(inner.clone(), request),
        ShaderSourceKind::Reference(source) if !source.starts_with("https://") => {
            let body = serde_json::json!({"source":source}).to_string();
            let callback_inner = inner.clone();
            let callback_request = request.clone();
            let url = format!(
                "{}/api/file/shader-source",
                crate::daemon_base::daemon_base()
            );
            if !crate::live_sync::post_json_with_status(
                &url,
                &body,
                Rc::new(move |status, body| {
                    let result = if status == 200 {
                        serde_json::from_str::<serde_json::Value>(&body)
                            .ok()
                            .and_then(|json| json["glsl"].as_str().map(str::to_owned))
                    } else {
                        None
                    };
                    finish(
                        callback_inner.clone(),
                        callback_request.clone(),
                        result
                            .map(|glsl| ShaderSourceFile {
                                glsl,
                                name: String::new(),
                            })
                            .ok_or_else(|| {
                                "Shader source was not found in the document folder.".into()
                            }),
                    );
                }),
            ) {
                finish(
                    inner.clone(),
                    request,
                    Err("The document folder is unavailable.".into()),
                );
            }
        }
        _ => {
            let url = match &request.kind {
                ShaderSourceKind::Sample(sample) => sample.source_url().into(),
                ShaderSourceKind::Catalog(index) => {
                    let Some((_, tile)) = op_editor_core::pen_shader_catalog::tile(*index) else {
                        return;
                    };
                    tile.source_url()
                }
                ShaderSourceKind::Reference(url) => url.clone(),
                ShaderSourceKind::File => unreachable!(),
            };
            let inner = inner.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = fetch_shader_source(&url, MAX_SOURCE_BYTES)
                    .await
                    .ok()
                    .and_then(|data| data.as_string())
                    .map(|glsl| ShaderSourceFile { glsl, name: url })
                    .ok_or_else(|| "Shader source could not be loaded.".into());
                finish(inner, request, result);
            });
        }
    }
}

fn pick<C: RepaintContext + 'static>(inner: Inner<C>, request: ShaderSourceRequest) {
    use op_editor_ui::widgets::property_panel_action::SHADER_EFFECT_FILE_ACCEPT;
    crate::dom_io::open_file_picker(
        SHADER_EFFECT_FILE_ACCEPT,
        Box::new(move |file| {
            if file.size() > MAX_SOURCE_BYTES as f64 {
                finish(inner, request, Err("Shader exceeds 32 KiB.".into()));
                return;
            }
            let name = file.name();
            crate::dom_io::read_file(
                file,
                crate::dom_io::ReadMode::Bytes,
                Box::new(move |value| {
                    let result = crate::dom_io::js_bytes(&value)
                        .and_then(|bytes| String::from_utf8(bytes).ok())
                        .map(|glsl| ShaderSourceFile { glsl, name })
                        .ok_or_else(|| "Shader file is not readable UTF-8.".into());
                    finish(inner, request, result);
                }),
            );
        }),
    );
}

fn finish<C: RepaintContext + 'static>(
    inner: Inner<C>,
    request: ShaderSourceRequest,
    result: Result<ShaderSourceFile, String>,
) {
    wasm_bindgen_futures::spawn_local(async move {
        if result.is_ok() {
            await_shader_compiler().await;
        }
        let Ok(mut shell) = inner.try_borrow_mut() else {
            return;
        };
        if model::finish_shader_source(
            shell.host_mut().editor_state_mut(),
            request,
            result,
            |source| {
                let message = validate_shader_source(source);
                if message.is_empty() {
                    Ok(())
                } else {
                    Err(message)
                }
            },
        ) {
            shell.host_mut().mark_shader_source_changed();
            let _ = shell.repaint();
        }
    });
}
