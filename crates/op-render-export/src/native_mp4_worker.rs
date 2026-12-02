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
mod error;
pub use error::WorkerError;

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
) -> Result<Vec<u8>, WorkerError> {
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
    })?;
    if payload.len() > MAX_SNAPSHOT_BYTES {
        return Err(WorkerError::SnapshotTooLarge {
            observed_bytes: payload.len(),
            limit: MAX_SNAPSHOT_BYTES,
        });
    }
    Ok(payload)
}

pub fn run_snapshot(input: impl Read) -> Result<Vec<u8>, WorkerError> {
    let mut bytes = Vec::new();
    input
        .take(MAX_SNAPSHOT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_SNAPSHOT_BYTES {
        return Err(WorkerError::SnapshotTooLarge {
            observed_bytes: bytes.len(),
            limit: MAX_SNAPSHOT_BYTES,
        });
    }
    let request: Snapshot = serde_json::from_slice(&bytes)?;
    drop(bytes);
    if request.version != VERSION {
        return Err(WorkerError::ProtocolVersion {
            received: request.version,
            expected: VERSION,
        });
    }
    check_format(&request.plan)?;
    let authored = relative_image_sources(&request.document);
    if let Some(key) = request
        .project_images
        .keys()
        .find(|key| !authored.contains(*key))
    {
        return Err(WorkerError::UnreferencedImage { key: key.clone() });
    }
    let received = request.project_images.len();
    let images = ProjectImages::from_wire(serde_json::to_value(request.project_images)?);
    if images.len() != received {
        return Err(WorkerError::InvalidImageBindings {
            received,
            accepted: images.len(),
        });
    }
    let mut state = EditorState::from_document(request.document);
    if !state.set_active_page(request.active_page) {
        return Err(WorkerError::ActivePageOutOfBounds {
            index: request.active_page,
        });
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
        assets::validate(selected).map_err(|error| crate::ExportError::MotionEncoding {
            format: "MP4",
            reason: error.to_string(),
        })
    })?;
    Ok(bytes)
}

fn check_format(plan: &MotionExportRequest) -> Result<(), WorkerError> {
    if plan.format == MotionExportFormat::Mp4 {
        Ok(())
    } else {
        Err(WorkerError::NonMp4Plan {
            format: plan.format,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::motion_export::{MotionExportBackground, MotionExportTrigger};

    fn plan(format: MotionExportFormat) -> MotionExportRequest {
        MotionExportRequest {
            root_id: "board".to_owned(),
            format,
            trigger: MotionExportTrigger::Mount,
            fps: 12,
            scale: 1.0,
            duration_ms: None,
            repeat: true,
            background: MotionExportBackground::White,
            reduced_motion: None,
        }
    }

    #[test]
    fn worker_error_keeps_wire_version_and_plan_details() {
        let state = EditorState::new();
        let images = ProjectImages::default();
        let error = freeze(&state, plan(MotionExportFormat::Gif), &images).unwrap_err();
        assert!(matches!(
            error,
            WorkerError::NonMp4Plan {
                format: MotionExportFormat::Gif
            }
        ));
        assert_eq!(
            error.to_string(),
            "the isolated worker accepts only an MP4 export plan"
        );

        let snapshot = freeze(&state, plan(MotionExportFormat::Mp4), &images).unwrap();
        let mut wire: serde_json::Value = serde_json::from_slice(&snapshot).unwrap();
        assert_eq!(wire["version"], VERSION);
        wire["version"] = 0.into();
        let error = run_snapshot(serde_json::to_vec(&wire).unwrap().as_slice()).unwrap_err();
        assert!(matches!(
            error,
            WorkerError::ProtocolVersion {
                received: 0,
                expected: VERSION
            }
        ));
        assert_eq!(error.to_string(), "unsupported MP4 worker protocol version");
    }

    #[test]
    fn bitmap_diagnostics_keep_the_existing_unicode_truncation() {
        let kept = format!("{}\"\\", "素材".repeat(69));
        let reference = format!("{kept}omitted.png");
        let error = WorkerError::ImageUnavailable { reference };
        assert_eq!(
            error.to_string(),
            format!("image missing from the authorized snapshot or not local: {kept:?}")
        );
    }
}
