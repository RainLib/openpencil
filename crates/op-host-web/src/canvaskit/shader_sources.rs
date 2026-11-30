//! Native shader sources staged in the existing synchronous Web text module.
//! This changes packaging only: CanvasKit compiles the same source and the
//! Rust contracts below it still own the binding metadata.

use std::borrow::Cow;

#[cfg(all(feature = "canvaskit", target_arch = "wasm32"))]
use wasm_bindgen::prelude::*;

#[cfg(all(feature = "canvaskit", target_arch = "wasm32"))]
#[wasm_bindgen(raw_module = "./assets/editor-text-assets.js")]
extern "C" {
    #[wasm_bindgen(js_name = canvasKitShaderSource)]
    fn staged_source(name: &str) -> String;
}

#[cfg(all(feature = "canvaskit", target_arch = "wasm32"))]
pub(super) fn source(name: &str) -> Cow<'static, str> {
    Cow::Owned(staged_source(name))
}

// The standalone Web SDK does not ship the editor text module.
#[cfg(not(all(feature = "canvaskit", target_arch = "wasm32")))]
pub(super) fn source(name: &str) -> Cow<'static, str> {
    use op_editor_ui::render_backend::{
        ADAPTIVE_CONTRAST_BLENDER_SKSL, LINEAR_BURN_SKSL, ORDERED_SHADOW_BLEND_SKSL,
    };
    Cow::Borrowed(match name {
        "adaptive_contrast" => ADAPTIVE_CONTRAST_BLENDER_SKSL,
        "linear_burn" => LINEAR_BURN_SKSL,
        "ordered_shadow_blend" => ORDERED_SHADOW_BLEND_SKSL,
        _ => unreachable!("unknown standalone CanvasKit shader"),
    })
}
