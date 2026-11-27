//! Freeze the caller's own live document without touching its files or editor state.

use serde_json::Value;

use super::{Capture, Error};
use crate::web_canvas_server::{tenant::TenantRegistry, tenant_auth::ResolvedIdentity};

const MAX_ARTIFACT_BYTES: usize = 4 * 1024 * 1024;
const PREVIEW_SIDE: f32 = 1440.0;

pub(super) fn current(registry: &TenantRegistry, who: &ResolvedIdentity) -> Result<Capture, Error> {
    // Never follow a shared live-canvas lease. Capture a single coherent
    // revision, then drop its lock before building layout or painting.
    let (doc, page_index, theme, live_version) = {
        let lease = registry.lease_for(who).map_err(|_| Error::Unavailable)?;
        let state = lease.state().lock().map_err(|_| Error::Unavailable)?;
        let editor = &state.editor;
        (
            editor.doc.clone(),
            editor.ui.active_page_index,
            editor.ui.variables.active_theme.clone(),
            state.version,
        )
    };
    let source = serde_json::to_vec(&doc).map_err(|_| Error::PreviewUnavailable)?;
    if source.len() > MAX_ARTIFACT_BYTES {
        return Err(Error::ArtifactTooLarge);
    }
    // This local lane does not package media. Refuse image nodes, image fills
    // (including overrides), and timed media rather than fetching a URL or
    // reading a path from a review request or a shared renderer cache.
    let raw: Value = serde_json::from_slice(&source).map_err(|_| Error::PreviewUnavailable)?;
    if contains_media(&raw) {
        return Err(Error::AssetsNotPackaged);
    }
    let scene = op_pen_loader::pen_document_to_layout_scene(&doc, &theme, page_index);
    let page = scene.active_page().ok_or(Error::PreviewUnavailable)?;
    let bounds = op_render_export::page_bounds(page).ok_or(Error::PreviewUnavailable)?;
    let side = bounds.size.x.max(bounds.size.y);
    if !side.is_finite() || side <= 0.0 {
        return Err(Error::PreviewUnavailable);
    }
    let preview = op_render_export::render_page_raster_bytes(
        page,
        op_render_export::RasterFormat::Png,
        (PREVIEW_SIDE / side).min(1.0),
    )
    .map_err(|_| Error::PreviewUnavailable)?;
    if preview.len() > MAX_ARTIFACT_BYTES {
        return Err(Error::ArtifactTooLarge);
    }
    Ok(Capture {
        title: label(doc.name.as_deref(), "Untitled design"),
        page: label(
            doc.pages
                .as_ref()
                .and_then(|pages| pages.get(page_index))
                .map(|page| page.name.as_str()),
            "Canvas",
        ),
        live_version,
        preview: preview.into(),
        source: source.into(),
    })
}

fn label(name: Option<&str>, fallback: &str) -> String {
    name.map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback)
        .chars()
        .take(160)
        .collect()
}

pub(super) fn contains_media(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            matches!(
                map.get("type").and_then(Value::as_str),
                Some("image" | "video" | "audio")
            ) || map.values().any(contains_media)
        }
        Value::Array(items) => items.iter().any(contains_media),
        _ => false,
    }
}
