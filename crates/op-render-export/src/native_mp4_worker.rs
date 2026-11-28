//! One-shot local IPC for the opt-in desktop CPU MP4 worker. No path, cache,
//! session credential, or network request is part of this protocol.

use std::collections::BTreeMap;
use std::io::Read;

use jian_ops_schema::{node::ImageSrc, PenDocument};
use op_editor_core::motion_export::{MotionExportFormat, MotionExportRequest};
use op_editor_core::project_images::{relative_image_sources, ProjectImages};
use op_editor_core::{EditorState, NodeId};
use serde::{Deserialize, Serialize};

mod assets;

pub const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
pub const RESPONSE: &[u8] = b"OPMP4\0\x01";
const VERSION: u8 = 1;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Snapshot {
    version: u8,
    document: PenDocument,
    active_page: usize,
    active_theme: BTreeMap<String, String>,
    preserve_authored_geometry: bool,
    full_content: bool,
    selection: Option<String>,
    plan: MotionExportRequest,
    project_images: BTreeMap<String, ImageSrc>,
}

/// The native caller supplies the fresh load from its existing project grant.
/// Render-only bindings are never written to the document or live sync.
pub fn freeze(
    state: &EditorState,
    plan: MotionExportRequest,
    authorized: &ProjectImages,
) -> Result<Vec<u8>, String> {
    check_format(&plan)?;
    let selection = (state.selection_count() == 1 && state.selection.anchor.is_real())
        .then(|| state.selection.anchor.as_str().to_owned());
    let authored = relative_image_sources(&state.doc);
    let project_images = authorized
        .as_map()
        .into_iter()
        .flatten()
        .filter(|(key, _)| authored.contains(*key))
        .map(|(key, image)| (key.clone(), image.clone()))
        .collect();
    let payload = serde_json::to_vec(&Snapshot {
        version: VERSION,
        document: state.doc.clone(),
        active_page: state.ui.active_page_index,
        active_theme: state.ui.variables.active_theme.clone(),
        preserve_authored_geometry: state.editor_ui.preserve_authored_geometry,
        full_content: state.editor_ui.workspace.visible,
        selection,
        plan,
        project_images,
    })
    .map_err(|error| error.to_string())?;
    if payload.len() > MAX_SNAPSHOT_BYTES {
        return Err("MP4 worker snapshot exceeds 64 MiB".into());
    }
    Ok(payload)
}

pub fn run_snapshot(input: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    input
        .take(MAX_SNAPSHOT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_SNAPSHOT_BYTES {
        return Err("MP4 worker snapshot exceeds 64 MiB".into());
    }
    let request: Snapshot = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    drop(bytes);
    if request.version != VERSION {
        return Err("unsupported MP4 worker protocol version".into());
    }
    check_format(&request.plan)?;
    let authored = relative_image_sources(&request.document);
    if request
        .project_images
        .keys()
        .any(|key| !authored.contains(key))
    {
        return Err("MP4 worker received an image not referenced by this document".into());
    }
    let received = request.project_images.len();
    let images = ProjectImages::from_wire(
        serde_json::to_value(request.project_images).map_err(|error| error.to_string())?,
    );
    if images.len() != received {
        return Err("invalid or oversized MP4 worker image bindings".into());
    }
    let mut state = EditorState::from_document(request.document);
    if !state.set_active_page(request.active_page) {
        return Err("MP4 worker active page is out of bounds".into());
    }
    if let Some(id) = request.selection {
        if let Some(id) = NodeId::new_opt(id) {
            state.set_single_selection(id);
        }
    }
    state.ui.variables.active_theme = request.active_theme;
    state.editor_ui.preserve_authored_geometry = request.preserve_authored_geometry;
    state.editor_ui.workspace.visible = request.full_content;
    state.project_images = images;
    let (_, bytes) = crate::editor::render_motion_checked(&state, &request.plan, |scene, root| {
        if op_editor_core::audio_tracks::collect_audio_tracks(
            root,
            &request.plan.trigger.as_clip_trigger(),
        )
        .iter()
        .any(|(_, track)| !track.muted)
        {
            return Err(crate::ExportError::UnsupportedFormat {
                format: "isolated MP4 worker with a soundtrack",
            });
        }
        let selected = scene
            .active_page()
            .and_then(|page| page.find(&request.plan.root_id))
            .ok_or_else(|| crate::ExportError::NodeNotFoundOnActivePage {
                node_id: request.plan.root_id.clone(),
            })?;
        assets::validate(selected).map_err(|reason| crate::ExportError::MotionEncoding {
            format: "MP4",
            reason,
        })
    })
    .map_err(|error| error.to_string())?;
    Ok(bytes)
}

fn check_format(plan: &MotionExportRequest) -> Result<(), String> {
    if plan.format == MotionExportFormat::Mp4 {
        Ok(())
    } else {
        Err("the isolated worker accepts only an MP4 export plan".into())
    }
}
