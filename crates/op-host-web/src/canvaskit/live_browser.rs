//! Mount-time seam for the Web-only DOM Browser overlay.

use std::{cell::RefCell, rc::Rc};

use op_editor_core::{
    browser_layer::{self, BrowserSource},
    EditorState,
};
use wasm_bindgen::prelude::*;

use super::inner::CkInner;

#[wasm_bindgen]
extern "C" {
    type BrowserOverlay;
    #[wasm_bindgen(method, structural)]
    fn browse(this: &BrowserOverlay) -> bool;
    #[wasm_bindgen(method, structural, js_name = browseActive)]
    fn browse_active(this: &BrowserOverlay) -> bool;
    #[wasm_bindgen(method, structural, js_name = retainedKey)]
    fn retained_key(this: &BrowserOverlay) -> Option<String>;
}

#[wasm_bindgen(module = "/src/live_browser_mask.js")]
extern "C" {
    #[wasm_bindgen(js_name = installCanvasBrowserClip)]
    fn install_canvas_clip(overlay: &BrowserOverlay);
}

#[wasm_bindgen(module = "/src/live_browser_overlay.js")]
extern "C" {
    #[wasm_bindgen(js_name = createLiveBrowserOverlay)]
    fn create(
        canvas: &web_sys::HtmlCanvasElement,
        edit: &js_sys::Function,
        daemon_origin: &str,
    ) -> BrowserOverlay;
    #[wasm_bindgen(js_name = syncLiveBrowserOverlay)]
    fn sync(overlay: &BrowserOverlay, payload: &str);
    #[wasm_bindgen(js_name = supportsLiveBrowserPresentation)]
    fn supports_presentation(overlay: &BrowserOverlay) -> bool;
    #[wasm_bindgen(js_name = supportsLiveBrowserSidebar)]
    fn supports_sidebar(overlay: &BrowserOverlay) -> bool;
    #[wasm_bindgen(js_name = isLiveBrowserSidebarOpen)]
    fn sidebar_open(overlay: &BrowserOverlay) -> bool;
    #[wasm_bindgen(js_name = disposeLiveBrowserOverlay)]
    fn dispose(overlay: &BrowserOverlay);
}

pub(super) struct LiveBrowserOverlay {
    object: BrowserOverlay,
    presentation_supported: bool,
    sidebar_supported: bool,
    body_click_wake: crate::layer_copy_feedback::Wake,
    denied_origins: Vec<url::Origin>,
    inline_gate: Rc<RefCell<Option<(String, String)>>>,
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
        let inline_gate = Rc::new(RefCell::new(None));
        let callback_gate = Rc::clone(&inline_gate);
        let edit = Closure::new(
            move |key: String, command: String, value: String| -> String {
                if command == "ui" {
                    crate::repaint_coalescer::request();
                    return String::new();
                }
                // A Rust canvas action already validated this one exact slot
                // and address. The DOM callback is synchronous during paint,
                // when CkInner is already borrowed by its frame pump.
                if command == "activate"
                    && callback_gate
                        .borrow_mut()
                        .take_if(|(id, url)| *id == key && *url == value)
                        .is_some()
                {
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
        install_canvas_clip(&object);
        Some(Self {
            presentation_supported: supports_presentation(&object),
            sidebar_supported: supports_sidebar(&object),
            body_click_wake: Default::default(),
            object,
            denied_origins: std::iter::once(editor_origin)
                .chain(daemon_origin)
                .collect(),
            inline_gate,
            _edit: edit,
        })
    }

    pub(super) fn sync_capabilities(&self, state: &mut EditorState) {
        browser_layer::set_authoring_denied_origins(state, &self.denied_origins);
        browser_layer::set_inline_capability(state, self.sidebar_supported);
        browser_layer::set_inline_active(state, self.object.browse_active());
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
        let retained = self.object.retained_key();
        let mut view = host.take_live_browser_view(w, h, retained.as_deref());
        self.body_click_wake.schedule(
            host.now_ms(),
            browser_layer::canvas_body_click_deadline(host.editor_state()),
        );
        let payload = serde_json::to_string(&view).unwrap_or_else(|_| "null".to_owned());
        sync(&self.object, &payload);
        if let Some(intent) = view.inline_activation.take() {
            self.inline_gate.replace(Some((intent.key, intent.url)));
            if !self.object.browse() {
                if let Some(camera) = intent.camera {
                    camera.restore(host.editor_state_mut());
                }
            }
            self.inline_gate.take();
            crate::repaint_coalescer::request();
        }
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
