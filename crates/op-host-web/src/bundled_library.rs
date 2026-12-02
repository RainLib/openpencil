//! Dedicated browser route for the shipped, non-daemon component catalogue.

use op_editor_core::{
    editor_ui_state::chrome::BrowserLibraryMenu, EditorState, FileAction, Locale, PenNodeExt,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

pub(crate) mod comments;
#[cfg(test)]
mod tests;

const MODE_PARAM: &str = "openpencil-library";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Standard { offer_library: bool },
    Library { locale: Locale },
}

impl Mode {
    pub(crate) fn library(self) -> bool {
        matches!(self, Self::Library { .. })
    }

    pub(crate) fn menu(self) -> BrowserLibraryMenu {
        match self {
            Self::Library { .. } => BrowserLibraryMenu::DownloadCopy,
            Self::Standard {
                offer_library: true,
            } => BrowserLibraryMenu::OpenInNewTab,
            Self::Standard {
                offer_library: false,
            } => BrowserLibraryMenu::Unavailable,
        }
    }
}

fn resolve_mode(top_level_product: bool, search: &str) -> Result<Mode, &'static str> {
    let query = url::form_urlencoded::parse(search.trim_start_matches('?').as_bytes());
    let mut requested = None;
    let mut duplicate = false;
    let mut locale = Locale::EnUs;
    let mut library_extra = false;
    let mut embedded_or_review = false;
    for (key, value) in query {
        match key.as_ref() {
            MODE_PARAM => duplicate |= requested.replace(value).is_some(),
            "locale" => locale = Locale::from_tag(&value).unwrap_or(Locale::EnUs),
            "embed" | "tenant" | "viewer" | "share" | "review" | "snapshot" => {
                embedded_or_review = true;
            }
            "chat" if value == "host" => embedded_or_review = true,
            _ => library_extra = true,
        }
    }
    let supported = top_level_product && !embedded_or_review;
    match requested.as_deref() {
        None => Ok(Mode::Standard {
            offer_library: supported,
        }),
        Some("starter") if supported && !duplicate && !library_extra => {
            Ok(Mode::Library { locale })
        }
        // An explicit library URL always fails closed, even in an embed.
        _ => Err("The bundled library must open in a separate editor browser tab."),
    }
}

pub(crate) fn page_mode(window: &web_sys::Window) -> Result<Mode, JsValue> {
    let location = window.location();
    let product = window
        .top()
        .ok()
        .flatten()
        .is_some_and(|top| js_sys::Object::is(window.as_ref(), top.as_ref()))
        && location
            .protocol()
            .is_ok_and(|protocol| matches!(protocol.as_str(), "http:" | "https:"))
        && location
            .pathname()
            .is_ok_and(|path| matches!(path.as_str(), "/" | "/index.html"));
    resolve_mode(product, &location.search().unwrap_or_default()).map_err(JsValue::from_str)
}

#[wasm_bindgen(module = "/src/web_bundled_library.js")]
extern "C" {
    #[wasm_bindgen(catch, js_name = openBundledLibraryTab)]
    fn open_library_tab(locale: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(js_name = fetchBundledLibrary)]
    fn fetch_library() -> js_sys::Promise;
}

pub(crate) fn file_menu_locale(state: &EditorState) -> Option<Locale> {
    if state.editor_ui.browser_library_menu != BrowserLibraryMenu::OpenInNewTab
        || state.editor_ui.embed != op_editor_core::EmbedHost::None
        || state.editor_ui.host_owns_chat
        || state.read_only_canvas()
    {
        return None;
    }
    Some(state.editor_ui.effective_locale())
}

pub(crate) fn open_from_file_menu(locale: Locale) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("No editor window"))?;
    if page_mode(&window)?
        == (Mode::Standard {
            offer_library: true,
        })
    {
        open_library_tab(locale.code())?;
    }
    Ok(())
}

pub(crate) fn allows_file_action(action: FileAction) -> bool {
    // All routes to a daemon file or document mutation are outside this mode.
    action == FileAction::SaveAs
}

pub(crate) async fn load(locale: Locale) -> Result<EditorState, JsValue> {
    let source = JsFuture::from(fetch_library())
        .await?
        .as_string()
        .ok_or_else(|| JsValue::from_str("Invalid starter library response"))?;
    let mut state = load_source(&source, locale).map_err(JsValue::from_str)?;
    if let Some(theme) = crate::web_settings::theme::stored_device_theme() {
        state.editor_ui.theme_mode = theme;
    }
    Ok(state)
}

fn load_source(source: &str, locale: Locale) -> Result<EditorState, &'static str> {
    // This is strict app-owned .op, not an import, URL or document chosen by
    // the opening tab. Never substitute the default or a daemon document.
    let document = jian_ops_schema::load_str(source)
        .map_err(|_| "Invalid bundled starter archive")?
        .value;
    let state = EditorState::from_document(document);
    let children = state.active_children();
    let expected_page = state
        .doc
        .pages
        .as_ref()
        .and_then(|pages| pages.first())
        .is_some_and(|page| page.id == "starter-components");
    if !expected_page
        || children
            .first()
            .is_none_or(|node| node.id_str() != "starter-overview")
        || children
            .get(1)
            .is_none_or(|node| node.id_str() != "starter-catalog")
        || state.validate().is_err()
        || !state
            .components
            .is_document_backed(&op_editor_core::NodeId::new("cat-table"))
    {
        return Err("The starter archive does not contain the bundled component catalogue.");
    }
    let mut state = state.into_bundled_library();
    let ui = &mut state.editor_ui;
    ui.locale = locale;
    ui.browser_library_menu = BrowserLibraryMenu::DownloadCopy;
    // Use the shipped fonts without asking this isolated tab for OS fonts.
    ui.system_fonts_loaded = true;
    ui.home.hide();
    ui.enter_chat_tab();
    ui.file_name_display = Some(op_i18n::translate(locale, "bundledLibrary.title").to_owned());
    Ok(state)
}
