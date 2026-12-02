//! Connect the shell's asset request queue to the transport-free skills source.
//! Neither registry depends on the other crate.

use op_editor_core::web_assets::WebAssetState;

pub const STYLE_GUIDES_ROUTE: &str = "/pkg/assets/style-guides-v1.json";

/// Called by the browser transport before publishing Ready. An invalid body
/// must not become a permanent empty catalogue.
pub fn install(bytes: &[u8]) -> bool {
    #[cfg(all(feature = "runtime-style-guides", target_arch = "wasm32"))]
    {
        op_ai_skills::style_guide::install_runtime_style_guides(bytes)
    }
    #[cfg(not(all(feature = "runtime-style-guides", target_arch = "wasm32")))]
    {
        let _ = bytes;
        false
    }
}

/// Paint can claim the first request but never retry a failure. Only a later
/// explicit Styles entry owns a retry, regardless of repaint rate.
pub(crate) fn visible_catalogue() -> WebAssetState {
    request(false).0
}

pub(crate) fn request_on_use() -> bool {
    request(true).1
}

/// A bare pin may be a built-in id even when a local import uses the same
/// display name. Don't render a wrong chip while the catalogue is pending.
pub(crate) fn pin_ready(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty()
        && (id.starts_with(op_ai_skills::style_guide::USER_STYLE_ID_PREFIX)
            || visible_catalogue() == WebAssetState::Ready)
}

fn request(explicit: bool) -> (WebAssetState, bool) {
    if op_ai_skills::style_guide::builtin_style_guides_ready() {
        return (WebAssetState::Ready, false);
    }
    let state = op_editor_core::web_assets::state(STYLE_GUIDES_ROUTE);
    if should_request(state, explicit) {
        op_editor_core::web_assets::request(STYLE_GUIDES_ROUTE);
        (WebAssetState::Pending, true)
    } else {
        (state, false)
    }
}

fn should_request(state: WebAssetState, explicit: bool) -> bool {
    state == WebAssetState::Absent || (state == WebAssetState::Failed && explicit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_catalogue_retry_needs_user_intent_and_never_restarts_pending_or_ready() {
        assert!(should_request(WebAssetState::Absent, false));
        assert!(!should_request(WebAssetState::Failed, false));
        assert!(should_request(WebAssetState::Failed, true));
        for state in [WebAssetState::Pending, WebAssetState::Ready] {
            assert!(!should_request(state, true));
            assert!(!should_request(state, false));
        }
        assert!(pin_ready("user:local-design"));
        assert!(!pin_ready("  "));
    }
}
