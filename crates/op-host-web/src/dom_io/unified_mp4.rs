//! The explicit MP4 action for an editor opened from its own local daemon.

use std::net::{Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

#[derive(Debug, PartialEq, Eq)]
enum Health {
    Supported,
    Unavailable,
    NoEncoder,
}

/// A page opened on the user's daemon already knows its origin. Do not
/// guess a port or reach out from a remote page or an off-origin fallback.
fn local_daemon_port(origin: &str, configured_base: &str) -> Option<u16> {
    if origin != configured_base {
        return None;
    }
    let url = Url::parse(origin).ok()?;
    let loopback = match url.host()? {
        Host::Ipv4(ip) => ip == Ipv4Addr::LOCALHOST,
        Host::Ipv6(ip) => ip == Ipv6Addr::LOCALHOST,
        Host::Domain(_) => false,
    };
    (loopback && url.scheme() == "http" && url.origin().ascii_serialization() == origin)
        .then(|| url.port_or_known_default())
        .flatten()
}

fn read_health(raw: &str, port: u16) -> Health {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Health::Unavailable;
    };
    if data["running"] != true
        || data["port"].as_u64() != Some(u64::from(port))
        || data["server"] != "openpencil-mcp"
        || data["mode"] != "web-canvas"
        || data["serveMode"] != "local"
    {
        return Health::Unavailable;
    }
    if data["motionMp4"] == true {
        Health::Supported
    } else {
        Health::NoEncoder
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::{local_daemon_port, read_health, Health};
    use crate::file_actions::DocumentExportError;
    use crate::repaint_ctx::RepaintContext;
    use op_editor_core::editor_toast::EditorToastLevel;
    use std::rc::Rc;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        AbortSignal, Request, RequestCache, RequestCredentials, RequestInit, RequestMode,
        RequestRedirect, Response,
    };

    const NEED_LOCAL: &str = "export.localMp4NeedLocal";
    const UNAVAILABLE: &str = "export.localMp4Unavailable";
    const NO_ENCODER: &str = "export.localMp4NoEncoder";
    const FAILED: &str = "export.localMp4Failed";

    fn note<C: RepaintContext + 'static>(
        inner: &super::super::InnerRc<C>,
        key: &'static str,
        level: EditorToastLevel,
    ) {
        let mut ctx = inner.borrow_mut();
        let host = ctx.host_mut();
        host.editor_state_mut().editor_ui.show_toast(
            key,
            Vec::new(),
            level,
            crate::listener::now_ms_perf(),
        );
        host.mark_editor_state_dirty();
        let _ = ctx.repaint();
    }

    pub(in crate::dom_io) fn start<C: RepaintContext + 'static>(
        inner: &super::super::InnerRc<C>,
        body: Result<String, DocumentExportError>,
        file_name: String,
    ) {
        let origin = web_sys::window().and_then(|window| window.location().origin().ok());
        let Some((origin, port)) = origin.and_then(|origin| {
            if crate::daemon_base::tenant_param().is_some() {
                return None;
            }
            let port = local_daemon_port(&origin, &crate::daemon_base::daemon_base())?;
            Some((origin, port))
        }) else {
            note(inner, NEED_LOCAL, EditorToastLevel::Warn);
            return;
        };
        let body = match body {
            Ok(body) => body,
            Err(error) => {
                super::super::console_error(&format!("[local-mp4] {error}"));
                note(inner, FAILED, EditorToastLevel::Warn);
                return;
            }
        };
        note(inner, "export.localMp4Start", EditorToastLevel::Info);
        let inner = Rc::downgrade(inner);
        wasm_bindgen_futures::spawn_local(async move {
            let result = export(&origin, port, body, file_name).await;
            if let Some(inner) = inner.upgrade() {
                let (key, level) = match result {
                    Ok(()) => ("export.localMp4Done", EditorToastLevel::Info),
                    Err(key) => (key, EditorToastLevel::Warn),
                };
                note(&inner, key, level);
            }
        });
    }

    async fn export(
        origin: &str,
        port: u16,
        body: String,
        file_name: String,
    ) -> Result<(), &'static str> {
        // No document bytes go out until the same-origin endpoint proves it
        // is an available local OpenPencil daemon with the MP4 encoder.
        let status = json_request(origin, "/api/mcp/server", None)
            .await
            .map_err(|_| UNAVAILABLE)?;
        match read_health(&status, port) {
            Health::Supported => {}
            Health::Unavailable => return Err(UNAVAILABLE),
            Health::NoEncoder => return Err(NO_ENCODER),
        }
        let response = json_request(origin, "/api/export/motion", Some(&body))
            .await
            .map_err(|_| FAILED)?;
        let download =
            crate::file_actions::parse_raster_download_response(&response).map_err(|_| FAILED)?;
        if download.mime != "video/mp4" || download.bytes.get(4..8) != Some(b"ftyp") {
            return Err(FAILED);
        }
        crate::web_clipboard::download_bytes(&file_name, &download.mime, &download.bytes)
            .map_err(|_| FAILED)
    }

    async fn json_request(origin: &str, path: &str, body: Option<&str>) -> Result<String, JsValue> {
        let opts = RequestInit::new();
        opts.set_mode(RequestMode::SameOrigin);
        opts.set_redirect(RequestRedirect::Error);
        opts.set_credentials(RequestCredentials::Omit);
        opts.set_cache(RequestCache::NoStore);
        if let Some(body) = body {
            opts.set_method("POST");
            opts.set_body(&JsValue::from_str(body));
        } else {
            opts.set_signal(Some(&AbortSignal::timeout_with_u32(
                crate::live_sync::DAEMON_FETCH_TIMEOUT_MS,
            )));
        }
        let request = Request::new_with_str_and_init(&format!("{origin}{path}"), &opts)?;
        if body.is_some() {
            request.headers().set("Content-Type", "application/json")?;
        }
        let window = web_sys::window().ok_or(JsValue::NULL)?;
        let response: Response = JsFuture::from(window.fetch_with_request(&request))
            .await?
            .dyn_into()?;
        if !response.ok() {
            return Err(JsValue::from(response.status()));
        }
        JsFuture::from(response.text()?)
            .await?
            .as_string()
            .ok_or(JsValue::NULL)
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) use browser::start;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_configured_numeric_loopback_origin_is_eligible() {
        for origin in ["http://127.0.0.1:18956", "http://[::1]:18956"] {
            assert_eq!(local_daemon_port(origin, origin), Some(18956));
            assert_eq!(local_daemon_port(origin, "http://127.0.0.1:3100"), None);
        }
        for origin in [
            "null",
            "file:///app",
            "https://127.0.0.1:18956",
            "http://localhost:18956",
            "http://127.0.0.1.example.org:18956",
            "http://127.1:18956",
            "http://192.168.1.4:18956",
            "http://127.0.0.1:18956/?tenant=external",
            "http://user@127.0.0.1:18956",
        ] {
            assert_eq!(local_daemon_port(origin, origin), None, "{origin}");
        }
    }

    #[test]
    fn checks_daemon_identity_and_encoder_before_sending_a_snapshot() {
        let support = r#"{"running":true,"port":18956,"server":"openpencil-mcp","mode":"web-canvas","serveMode":"local","motionMp4":true}"#;
        assert_eq!(read_health(support, 18956), Health::Supported);
        assert_eq!(read_health(support, 18957), Health::Unavailable);
        assert_eq!(
            read_health(&support.replace("\"local\"", "\"online\""), 18956),
            Health::Unavailable
        );
        assert_eq!(read_health("<!doctype html>", 18956), Health::Unavailable);
        assert_eq!(
            read_health(
                &support.replace("\"motionMp4\":true", "\"motionMp4\":false"),
                18956
            ),
            Health::NoEncoder
        );
    }
}
