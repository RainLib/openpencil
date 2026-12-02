//! HTML-only property clipboard for catalogue fills. The file URI is
//! virtual and document-local. It never opens a path or confers a grant.

use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

use super::{
    catalog, gallery_open, queue_source, selected_targets, warn, Edit, EditorState,
    EditorToastLevel, ShaderGalleryScope, Target,
};

pub const MIME: &str = "text/html";
const PREFIX: &str = "<span data-pen-property-clipboard=\"";
const SUFFIX: &str = "\"></span>";
const MAX_HTML_BYTES: usize = 24 * 1024;

#[derive(Debug, Clone, Default)]
pub(super) struct Draft {
    scope: Option<u128>,
    pending: Option<CopyRequest>,
}

#[derive(Debug, Clone)]
pub struct CopyRequest {
    ticket: Arc<()>,
    target: Target,
    flat_index: usize,
}

impl CopyRequest {
    fn is_current(&self, state: &EditorState) -> bool {
        self.target.is_current(state)
            && gallery_open(state)
            && state
                .editor_ui
                .scene_template_center
                .shader_catalog_ticket
                .as_ref()
                .is_some_and(|ticket| Arc::ptr_eq(ticket, &self.ticket))
    }
}

type Uniforms = std::collections::BTreeMap<String, jian_ops_schema::style::ShaderUniformValue>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Property<T> {
    fills: ShaderFill<T>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShaderFill<T> {
    #[serde(rename = "type")]
    kind: String,
    enabled: bool,
    url: String,
    uniforms: T,
}

pub(super) fn queue(state: &mut EditorState, index: usize) -> bool {
    let ticket = Arc::new(());
    state.editor_ui.scene_template_center.shader_catalog_ticket = Some(ticket.clone());
    state.ui.shader_catalog.clipboard.pending = Some(CopyRequest {
        ticket,
        target: Target::capture(state),
        flat_index: index,
    });
    true
}

pub fn take_copy_request(state: &mut EditorState) -> Option<CopyRequest> {
    let copy = state.ui.shader_catalog.clipboard.pending.take()?;
    copy.is_current(state).then_some(copy)
}

/// The host mints a non-identifying scope so unrelated documents across
/// processes or browser tabs cannot resolve one another's virtual paths.
pub fn copy_html(
    state: &mut EditorState,
    request: &CopyRequest,
    mint_scope: impl FnOnce() -> Option<u128>,
) -> Option<String> {
    if !request.is_current(state) {
        return None;
    }
    let (_, tile) = catalog::tile(request.flat_index)?;
    let slot = &mut state.ui.shader_catalog.clipboard.scope;
    let scope = match *slot {
        Some(scope) => scope,
        None => *slot.insert(mint_scope()?),
    };
    let payload = Property {
        fills: ShaderFill {
            kind: "shader".into(),
            enabled: true,
            url: reference(scope, tile),
            uniforms: &tile.uniforms,
        },
    };
    let json = serde_json::to_vec(&payload).ok()?;
    let html = format!("{PREFIX}{}{SUFFIX}", STANDARD.encode(json));
    (html.len() <= MAX_HTML_BYTES).then_some(html)
}

pub fn finish_copy(
    state: &mut EditorState,
    request: CopyRequest,
    written: bool,
    now_ms: u64,
) -> bool {
    if !request.is_current(state) {
        return false;
    }
    state.editor_ui.scene_template_center.shader_catalog_ticket = None;
    state.editor_ui.show_toast(
        if written {
            "shaderCatalog.copied"
        } else {
            "shaderCatalog.copyFailed"
        },
        Vec::new(),
        if written {
            EditorToastLevel::Info
        } else {
            EditorToastLevel::Warn
        },
        now_ms,
    );
    true
}

/// Recognize property HTML before any generic HTML-to-artwork import. Only
/// this document's catalogue references resolve here, never a pasted URL.
/// True means the property MIME was consumed (including a reported failure).
pub fn paste_property(state: &mut EditorState, html: &str, now_ms: u64) -> bool {
    let Some((_, after)) = html.split_once(PREFIX) else {
        return false;
    };
    if html.len() <= MAX_HTML_BYTES {
        let index = after
            .split_once(SUFFIX)
            .and_then(|(encoded, _)| STANDARD.decode(encoded).ok())
            .and_then(|decoded| serde_json::from_slice::<Property<Uniforms>>(&decoded).ok())
            .and_then(|property| paste_index(state, property.fills));
        if let (Some(index), Some(ids)) = (index, selected_targets(state, false)) {
            let shader = ShaderGalleryScope::capture(state);
            if (shader.is_none() || super::inner_shadow::catalog_row_idle(state))
                && queue_source(state, index, Edit::Fill(ids), false, shader)
            {
                return true;
            }
        }
    }
    warn(
        state,
        "This Shader Fill does not resolve in the selected layers of this document.".into(),
        now_ms,
    );
    true
}

fn paste_index(state: &EditorState, fill: ShaderFill<Uniforms>) -> Option<usize> {
    if fill.kind != "shader" || !fill.enabled {
        return None;
    }
    let scope = state.ui.shader_catalog.clipboard.scope?;
    catalog::families()?
        .iter()
        .flat_map(|family| &family.tiles)
        .position(|tile| fill.url == reference(scope, tile) && fill.uniforms == tile.uniforms)
}

fn reference(scope: u128, tile: &catalog::Tile) -> String {
    format!(
        "file:///op-shader-{scope:032x}/{}",
        tile.document_reference()
    )
}
