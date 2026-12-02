//! Same input stream as the native replay, after a Desktop Open and raster decode.
#![cfg(target_os = "macos")]

#[path = "../../op-host-native/tests/common/selected_drag_replay.rs"]
mod selected_drag_replay;

#[test]
#[ignore = "requires OP_BROWSER_PAN_DOCUMENT pointing to a saved website import"]
fn move_and_pan_with_document_fonts_and_rasters() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Imported.op");
    selected_drag_replay::replay(
        |document| {
            std::fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
            op_host_services::doc_io::load_desktop_editor_state_with_report(
                &path,
                op_editor_core::Locale::EnUs,
            )
            .unwrap()
            .state
        },
        |resources| {
            use op_editor_ui::image_runtime::{
                cached_bytes_for, mark_decode_done, mark_decode_failed, take_pending_decodes,
            };
            let mut installed = 0;
            for job in take_pending_decodes(usize::MAX) {
                let Some(bytes) = cached_bytes_for(job.id) else {
                    mark_decode_done(job.id);
                    continue;
                };
                if let Some((image, coverage)) =
                    op_host_native::decode_raster_capped(&bytes, job.max_edge_px)
                {
                    resources
                        .backend_mut()
                        .install_raster_image(job.id, image, coverage);
                    installed += 1;
                    mark_decode_done(job.id);
                } else {
                    mark_decode_failed(job.id);
                }
            }
            installed
        },
        true,
    );
}
