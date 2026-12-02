//! Browser-local bridge to the prepared Figma companion and its Worker.

use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(module = "/src/figma_temp_worker.js")]
extern "C" {
    #[wasm_bindgen(js_name = opPrepareFigmaCodec)]
    fn op_prepare_figma_codec();

    #[wasm_bindgen(js_name = opStartFigmaTempImport, catch)]
    fn op_start_figma_temp_import(
        file: &web_sys::File,
        file_name: &str,
        session_id: &str,
        done: &js_sys::Function,
    ) -> Result<(), JsValue>;

    #[wasm_bindgen(js_name = opDeleteFigmaTempSession)]
    fn op_delete_figma_temp_session(session_id: &str, page_count: usize);

    #[wasm_bindgen(js_name = opCancelAllFigmaTempImports)]
    fn op_cancel_all_figma_temp_imports();

    #[wasm_bindgen(js_name = opImportFigmaLocally)]
    fn op_import_figma_locally(
        file: &web_sys::File,
        file_name: &str,
        current: &js_sys::Function,
    ) -> js_sys::Promise;

    #[wasm_bindgen(js_name = opQueueFigmaPaste)]
    fn op_queue_figma_paste(
        html: &str,
        current: &js_sys::Function,
        install: &js_sys::Function,
    ) -> js_sys::Promise;
}

/// Start the tab's preparation without awaiting it or instantiating the codec.
pub(crate) fn prepare() {
    op_prepare_figma_codec();
}

pub(crate) struct FigmaSource {
    pub full_document_json: String,
    pub warnings_json: String,
}

/// Successful output returned after the Worker has committed its manifest.
pub(crate) struct FigmaTempResult {
    pub session_id: String,
    pub page_count: usize,
    pub source: FigmaSource,
}

fn string_field(value: &JsValue, name: &str) -> Option<String> {
    js_sys::Reflect::get(value, &JsValue::from_str(name))
        .ok()
        .and_then(|field| field.as_string())
}

fn usize_field(value: &JsValue, name: &str) -> usize {
    js_sys::Reflect::get(value, &JsValue::from_str(name))
        .ok()
        .and_then(|field| field.as_f64())
        .filter(|number| number.is_finite() && *number >= 0.0)
        .map_or(0, |number| number as usize)
}

/// A Worker completion that could not be accepted.
///
/// `Display` reproduces the ad-hoc `String` messages this enum replaced byte
/// for byte, so the `[import-figma] isolated Worker unavailable (…)` warning
/// reads exactly the same. `Worker` is the JS-side message shown verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FigmaTempBridgeError {
    /// The Worker reported a failure with its own message.
    Worker(String),
    /// The Worker reported a failure with no message at all.
    WorkerSilent,
    /// The success payload carries no `sessionId`.
    MissingSessionId,
    /// The success payload converted zero pages.
    NoPages,
    /// The success payload carries no `fullDocumentJson`.
    MissingDocumentJson,
}

impl std::fmt::Display for FigmaTempBridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FigmaTempBridgeError::Worker(message) => write!(f, "{message}"),
            FigmaTempBridgeError::WorkerSilent => {
                write!(f, "Figma Worker failed without an error message")
            }
            FigmaTempBridgeError::MissingSessionId => {
                write!(f, "Figma Worker result is missing sessionId")
            }
            FigmaTempBridgeError::NoPages => write!(f, "Figma Worker result contains no pages"),
            FigmaTempBridgeError::MissingDocumentJson => {
                write!(f, "Figma Worker result is missing canonical JSON")
            }
        }
    }
}

impl std::error::Error for FigmaTempBridgeError {}

impl From<FigmaTempBridgeError> for String {
    fn from(error: FigmaTempBridgeError) -> String {
        error.to_string()
    }
}

fn parse_result(value: JsValue) -> Result<FigmaTempResult, FigmaTempBridgeError> {
    let ok = js_sys::Reflect::get(&value, &JsValue::from_str("ok"))
        .ok()
        .and_then(|field| field.as_bool())
        .unwrap_or(false);
    if !ok {
        return Err(string_field(&value, "error")
            .map_or(FigmaTempBridgeError::WorkerSilent, |message| {
                FigmaTempBridgeError::Worker(message)
            }));
    }
    let session_id =
        string_field(&value, "sessionId").ok_or(FigmaTempBridgeError::MissingSessionId)?;
    let page_count = usize_field(&value, "pageCount");
    if page_count == 0 {
        return Err(FigmaTempBridgeError::NoPages);
    }
    Ok(FigmaTempResult {
        session_id,
        page_count,
        source: parse_source(&value)?,
    })
}

fn parse_source(value: &JsValue) -> Result<FigmaSource, FigmaTempBridgeError> {
    let full_document_json =
        string_field(value, "fullDocumentJson").ok_or(FigmaTempBridgeError::MissingDocumentJson)?;
    let warnings_json = string_field(value, "warningsJson").unwrap_or_else(|| "[]".to_string());
    Ok(FigmaSource {
        full_document_json,
        warnings_json,
    })
}

/// Worker/IndexedDB compatibility route. The File still goes straight to the
/// codec, not the editor Wasm heap. The callback guards each async boundary.
pub(crate) async fn local_file(
    file: &web_sys::File,
    file_name: &str,
    is_current: impl FnMut() -> bool + 'static,
) -> Result<Option<FigmaSource>, FigmaTempBridgeError> {
    let current = Closure::<dyn FnMut() -> bool>::own_assert_unwind_safe(is_current);
    let result = JsFuture::from(op_import_figma_locally(
        file,
        file_name,
        current.as_ref().unchecked_ref(),
    ))
    .await;
    drop(current);
    match result {
        Ok(value) if value.is_null() => Ok(None),
        Ok(value) => parse_source(&value).map(Some),
        Err(error) => {
            let message = error
                .as_string()
                .or_else(|| string_field(&error, "message"));
            Err(message.map_or(
                FigmaTempBridgeError::WorkerSilent,
                FigmaTempBridgeError::Worker,
            ))
        }
    }
}

/// The browser adapter invokes installation inside the ordered queue item.
/// Keep the Rust closures alive until that item settles, even on cancellation.
pub(crate) fn queue_paste(
    html: &str,
    is_current: impl FnMut() -> bool + 'static,
    install: impl FnOnce(String) + 'static,
) {
    let current = Closure::<dyn FnMut() -> bool>::own_assert_unwind_safe(is_current);
    let install = Closure::<dyn FnMut(JsValue)>::once_assert_unwind_safe(move |value: JsValue| {
        if let Some(source) = value.as_string() {
            install(source);
        }
    });
    let queued = op_queue_figma_paste(
        html,
        current.as_ref().unchecked_ref(),
        install.as_ref().unchecked_ref(),
    );
    wasm_bindgen_futures::spawn_local(async move {
        let _ = JsFuture::from(queued).await;
        drop((current, install));
    });
}

/// Hand a browser `File` directly to the module Worker. The raw bytes never
/// cross Rust's main-thread WASM boundary.
pub(crate) fn start(
    file: &web_sys::File,
    file_name: &str,
    session_id: &str,
    done: impl FnOnce(Result<FigmaTempResult, FigmaTempBridgeError>) + 'static,
) -> Result<(), JsValue> {
    let done = Closure::<dyn FnMut(JsValue)>::once(move |value| done(parse_result(value)));
    let result =
        op_start_figma_temp_import(file, file_name, session_id, done.as_ref().unchecked_ref());
    // The JS adapter calls exactly once on success, IndexedDB failure, Worker
    // error, or construction/CSP failure. Keep the callback alive until then.
    if result.is_ok() {
        done.forget();
    }
    result
}

/// Remove a completed temp session whose callback lost the host import-
/// generation race (for example, the user opened another document first).
pub(crate) fn delete_session(session_id: &str, page_count: usize) {
    op_delete_figma_temp_session(session_id, page_count);
}

/// Terminate every isolated parser Worker before a new document replacement
/// takes ownership. The generation guard still decides whether a queued
/// completion may install or fall back.
#[cfg(target_arch = "wasm32")]
pub(crate) fn cancel_all() {
    op_cancel_all_figma_temp_imports();
}

/// Non-wasm unit tests never talk to the browser Worker bridge.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cancel_all() {}

#[cfg(all(test, target_arch = "wasm32"))]
mod tests {
    use super::*;

    #[test]
    fn failed_worker_result_preserves_the_error_for_fallback_logging() {
        let value = js_sys::Object::new();
        js_sys::Reflect::set(&value, &"ok".into(), &false.into()).unwrap();
        js_sys::Reflect::set(&value, &"error".into(), &"quota exceeded".into()).unwrap();
        let error = match parse_result(value.into()) {
            Ok(_) => panic!("failure result must not parse as success"),
            Err(error) => error,
        };
        assert_eq!(error.to_string(), "quota exceeded");
    }
}
