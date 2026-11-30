//! Mount-time seam for the Web-only DOM Browser overlay.

use std::{cell::RefCell, rc::Rc};

use op_editor_core::{
    browser_layer::{self, BrowserSource},
    EditorState,
};
use wasm_bindgen::prelude::*;

use super::inner::CkInner;

#[wasm_bindgen(module = "/src/live_browser_overlay.js")]
extern "C" {
    #[wasm_bindgen(js_name = createLiveBrowserOverlay)]
    fn create(
        canvas: &web_sys::HtmlCanvasElement,
        edit: &js_sys::Function,
        daemon_origin: &str,
    ) -> JsValue;
    #[wasm_bindgen(js_name = syncLiveBrowserOverlay)]
    fn sync(overlay: &JsValue, payload: &str);
    #[wasm_bindgen(js_name = supportsLiveBrowserPresentation)]
    fn supports_presentation(overlay: &JsValue) -> bool;
    #[wasm_bindgen(js_name = supportsLiveBrowserSidebar)]
    fn supports_sidebar(overlay: &JsValue) -> bool;
    #[wasm_bindgen(js_name = isLiveBrowserSidebarOpen)]
    fn sidebar_open(overlay: &JsValue) -> bool;
    #[wasm_bindgen(js_name = disposeLiveBrowserOverlay)]
    fn dispose(overlay: &JsValue);
}

pub(super) struct LiveBrowserOverlay {
    object: JsValue,
    presentation_supported: bool,
    sidebar_supported: bool,
    denied_origins: Vec<url::Origin>,
    _edit: Closure<dyn FnMut(String, String, String) -> String>,
}

impl LiveBrowserOverlay {
    /// Embedded clients and shared/tenant readers retain the inert placeholder.
    pub(super) fn install(
        inner: &Rc<RefCell<CkInner>>,
        canvas: &web_sys::HtmlCanvasElement,
    ) -> Option<Self> {
        let window = web_sys::window()?;
        if crate::vscode_bridge::in_iframe(&window) || crate::daemon_base::tenant_param().is_some()
        {
            return None;
        }
        let editor_origin = url::Url::parse(&window.location().href().ok()?)
            .ok()?
            .origin();
        let daemon_origin = url::Url::parse(&crate::daemon_base::daemon_base())
            .ok()
            .map(|url| url.origin());
        let denied = daemon_origin
            .as_ref()
            .map(url::Origin::ascii_serialization)
            .unwrap_or_default();
        let authored_editor = editor_origin.clone();
        let authored_daemon = daemon_origin.clone();
        let inner = Rc::downgrade(inner);
        let edit = Closure::new(
            move |key: String, command: String, value: String| -> String {
                if command == "ui" {
                    crate::repaint_coalescer::request();
                    return String::new();
                }
                let Some(inner) = inner.upgrade() else {
                    return "The editor is closed.".into();
                };
                let Ok(mut inner) = inner.try_borrow_mut() else {
                    return "Try again after the editor updates.".into();
                };
                let parsed = if command == "configure" {
                    let Some(source) = BrowserSource::parse(&value) else {
                        return "Use an HTTP(S) source URL without credentials, a query, or a fragment.".into();
                    };
                    if source.origin() == authored_editor
                        || authored_daemon.as_ref() == Some(&source.origin())
                    {
                        return "The editor's own address cannot be embedded.".into();
                    }
                    Some(source)
                } else {
                    None
                };
                if !inner
                    .host
                    .apply_live_browser_edit(&key, &command, parsed.as_ref(), &value)
                {
                    return "Browser layer changed. Select it again to continue.".into();
                }
                crate::repaint_coalescer::request();
                String::new()
            },
        );
        let object = create(canvas, edit.as_ref().unchecked_ref(), &denied);
        Some(Self {
            presentation_supported: supports_presentation(&object),
            sidebar_supported: supports_sidebar(&object),
            object,
            denied_origins: std::iter::once(editor_origin)
                .chain(daemon_origin)
                .collect(),
            _edit: edit,
        })
    }

    pub(super) fn sync_capabilities(&self, state: &mut EditorState) {
        browser_layer::set_authoring_denied_origins(state, &self.denied_origins);
        state
            .editor_ui
            .editor_navigation
            .browser_presentation
            .available = self.presentation_supported;
        browser_layer::set_sidebar_capability(
            state,
            self.sidebar_supported,
            sidebar_open(&self.object),
        );
    }

    pub(super) fn sync(&self, host: &mut crate::widget_host::WidgetHost, w: f32, h: f32) {
        let view = host.take_live_browser_view(w, h);
        let payload = serde_json::to_string(&view).unwrap_or_else(|_| "null".to_owned());
        sync(&self.object, &payload);
        browser_layer::set_sidebar_capability(
            host.editor_state_mut(),
            self.sidebar_supported,
            sidebar_open(&self.object),
        );
    }
}

impl Drop for LiveBrowserOverlay {
    fn drop(&mut self) {
        dispose(&self.object);
    }
}
