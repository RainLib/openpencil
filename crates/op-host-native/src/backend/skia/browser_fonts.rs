//! Mount a document's private aliases in a renderer-local Skia manager.
//! Never add them to the process-wide imported/user font registry.

use op_editor_core::browser_fonts::{BrowserFonts, ALIAS_PREFIX};
use skia_safe::{textlayout::TypefaceFontProvider, utils::OrderedFontMgr, FontMgr};

use super::NativeBackend;

pub(crate) fn browser_font_manager(fonts: &BrowserFonts) -> Option<FontMgr> {
    if fonts.is_empty() {
        return None;
    }
    jian_skia::with_font_lock(|| {
        let system = FontMgr::new();
        let mut provider = TypefaceFontProvider::new();
        for (id, bytes) in fonts.iter() {
            if let Some(face) = system.new_from_data(bytes, None) {
                let alias = format!("{ALIAS_PREFIX}{id}");
                provider.register_typeface(face, Some(alias.as_str()));
            }
        }
        let mut ordered = OrderedFontMgr::new();
        // FontResolver::new asks for the anonymous default face. The
        // platform manager handles that query; TypefaceFontProvider's
        // family matcher expects a non-null name. Digest aliases cannot
        // collide with the platform's conventional family names.
        ordered.append(system);
        ordered.append(provider);
        Some(ordered.into())
    })
}

impl NativeBackend {
    /// Swap the document-local face set without changing the process font
    /// registry. Temporary renderers use the returned set to restore scope.
    pub fn replace_browser_fonts(&mut self, fonts: &BrowserFonts) -> BrowserFonts {
        let previous = self.browser_fonts.clone();
        self.set_browser_fonts(fonts);
        previous
    }

    pub(crate) fn set_browser_fonts(&mut self, fonts: &BrowserFonts) {
        if !self.browser_fonts.same_snapshot(fonts) {
            let resolver = super::canvas_font_resolver_with_manager(browser_font_manager(fonts));
            self.paragraph_baseline = jian_skia::ParagraphBaseline::new(&resolver);
            self.shaped_text = super::shaped_text::ShapedText::new(&resolver);
            self.font_resolver = resolver;
            self.browser_fonts = fonts.clone();
        }
    }
}
