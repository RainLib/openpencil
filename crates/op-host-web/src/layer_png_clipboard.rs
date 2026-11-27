//! A trusted browser gesture may copy a PNG rendered by the same-origin local daemon.

use js_sys::{Array, Function, Object, Reflect, Uint8Array};
use op_editor_core::{EditorState, NodeId};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};
use web_sys::{Blob, BlobPropertyBag, ClipboardItem, Request, RequestInit, Response, Window};

const MIME: &str = "image/png";

pub(crate) fn available(health: &str) -> bool {
    has_local_daemon(health) && browser().is_some()
}

fn has_local_daemon(health: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(health).is_ok_and(|body| {
        body["running"] == true
            && body["mode"] == "web-canvas"
            && matches!(body["serveMode"].as_str(), Some("local" | "managed"))
    })
}

fn is_local_origin(origin: &str, base: &str) -> bool {
    use url::{Host, Url};
    origin == base
        && Url::parse(base).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && match url.host() {
                    Some(Host::Ipv4(ip)) => ip.is_loopback(),
                    Some(Host::Ipv6(ip)) => ip.is_loopback(),
                    Some(Host::Domain("localhost")) => true,
                    _ => false,
                }
        })
}

fn browser() -> Option<Window> {
    let window = web_sys::window()?;
    if !window.is_secure_context()
        || crate::vscode_bridge::in_iframe(&window)
        || !is_local_origin(
            &window.location().origin().ok()?,
            &crate::daemon_base::daemon_base(),
        )
    {
        return None;
    }
    let item = Reflect::get(&window, &JsValue::from_str("ClipboardItem")).ok()?;
    let navigator = window.navigator();
    let clipboard = Reflect::get(&navigator, &JsValue::from_str("clipboard")).ok()?;
    let user_activation = Reflect::get(&navigator, &JsValue::from_str("userActivation")).ok()?;
    if !item.is_function()
        || !user_activation.is_object()
        || !clipboard.is_object()
        || !Reflect::get(&clipboard, &JsValue::from_str("write"))
            .is_ok_and(|write| write.is_function())
    {
        return None;
    }
    if let Ok(supports) = Reflect::get(&item, &JsValue::from_str("supports")) {
        if let Some(supports) = supports.dyn_ref::<Function>() {
            if !supports
                .call1(&item, &JsValue::from_str(MIME))
                .is_ok_and(|result| result.as_bool() == Some(true))
            {
                return None;
            }
        }
    }
    Some(window)
}

pub(crate) fn write(state: &EditorState, id: &NodeId) -> Result<(), JsValue> {
    let window = browser()
        .filter(|window| window.navigator().user_activation().is_active())
        .ok_or_else(|| error("A trusted local clipboard action is required"))?;
    let body = crate::file_actions::layer_png_request_body(state, id)
        .map_err(|_| error("Could not prepare the selected layer for export"))?;
    let url = crate::daemon_base::daemon_url("/api/export/raster");
    let init = RequestInit::new();
    init.set_method("POST");
    init.set_mode(web_sys::RequestMode::SameOrigin);
    init.set_redirect(web_sys::RequestRedirect::Error);
    init.set_body_opt_str(Some(&body));
    let request = Request::new_with_str_and_init(&url, &init)?;
    request.headers().set("Content-Type", "application/json")?;
    if let Some(token) = crate::live_sync::daemon_token_for(&url) {
        request
            .headers()
            .set("Authorization", &format!("Bearer {token}"))?;
    }

    // Submit the ClipboardItem synchronously, before the gesture expires.
    // The Promise supplies a real PNG Blob once the existing exporter answers.
    let render_window = window.clone();
    let blob = future_to_promise(async move { fetch_png(&render_window, request).await });
    let formats = Object::new();
    Reflect::set(&formats, &JsValue::from_str(MIME), &blob)?;
    let item = ClipboardItem::new_with_record_from_str_to_blob_promise(&formats)?;
    let result = window
        .navigator()
        .clipboard()
        .write(&Array::of1(&item).into());
    spawn_local(async move {
        if let Err(cause) = JsFuture::from(result).await {
            web_sys::console::warn_2(&JsValue::from_str("Copy layer as PNG failed"), &cause);
        }
    });
    Ok(())
}

async fn fetch_png(window: &Window, request: Request) -> Result<JsValue, JsValue> {
    let response: Response = JsFuture::from(window.fetch_with_request(&request))
        .await?
        .dyn_into()?;
    if !response.ok() {
        return Err(error("The local raster exporter rejected the selection"));
    }
    let body = JsFuture::from(response.text()?)
        .await?
        .as_string()
        .unwrap_or_default();
    let png = crate::file_actions::parse_raster_download_response(&body)
        .map_err(|_| error("Invalid raster export response"))?;
    if png.mime != MIME || !png.bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(error("The selected-layer export was not PNG"));
    }
    let data = Uint8Array::from(png.bytes.as_slice());
    let properties = BlobPropertyBag::new();
    properties.set_type(MIME);
    Ok(Blob::new_with_u8_array_sequence_and_options(&Array::of1(&data), &properties)?.into())
}

fn error(message: &str) -> JsValue {
    js_sys::Error::new(message).into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_local_and_managed_canvas_daemons_offer_png_clipboard_export() {
        use super::has_local_daemon;
        for (mode, supported) in [("local", true), ("managed", true), ("online", false)] {
            let health = serde_json::json!({"running":true,"mode":"web-canvas","serveMode":mode});
            assert_eq!(has_local_daemon(&health.to_string()), supported);
        }
        assert!(!has_local_daemon(
            r#"{"running":false,"mode":"web-canvas","serveMode":"local"}"#
        ));
        assert!(!has_local_daemon(r#"{"running":true,"mode":"web-canvas"}"#));
    }

    #[test]
    fn only_same_origin_loopback_is_eligible_for_png_clipboard_export() {
        use super::is_local_origin;
        assert!(is_local_origin(
            "http://127.0.0.1:3100",
            "http://127.0.0.1:3100"
        ));
        assert!(is_local_origin(
            "http://localhost:3100",
            "http://localhost:3100"
        ));
        assert!(is_local_origin("http://[::1]:3100", "http://[::1]:3100"));
        for (origin, base) in [
            ("http://127.0.0.1:3100", "http://127.0.0.1:3000"),
            (
                "https://localhost.example.com",
                "https://localhost.example.com",
            ),
            ("https://example.com", "https://example.com"),
            ("http://192.168.1.7:3100", "http://192.168.1.7:3100"),
        ] {
            assert!(!is_local_origin(origin, base), "{origin} != {base}");
        }
    }
}
