//! macOS delivery of the real selected-layer PNG without conversion or text fallback.

use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
use objc2_foundation::{NSArray, NSData};
use op_editor_core::editor_ui_state::editor_menus::{CopyAsFormat, LAYER_PNG_COPY_SCALE};
use op_host_native::widget_host::WidgetHostNative;
use op_host_services::export::{render_node_raster_bytes, RasterFormat};

pub(crate) fn drain_layer_png(host: &mut WidgetHostNative, clock: std::time::Instant) {
    let now = || clock.elapsed().as_millis() as u64;
    if let Some(written) = deliver(host, write_image, now) {
        if !written {
            host.editor_state_mut().editor_ui.show_toast(
                "dialog.exportErrorTitle",
                Vec::new(),
                op_editor_core::editor_toast::EditorToastLevel::Warn,
                now(),
            );
        }
    }
}

fn deliver(
    host: &mut WidgetHostNative,
    write: impl FnOnce(Vec<u8>) -> bool,
    now: impl FnOnce() -> u64,
) -> Option<bool> {
    let (id, scene) = host.take_layer_png_copy()?;
    let png =
        render_node_raster_bytes(&scene, id.as_str(), RasterFormat::Png, LAYER_PNG_COPY_SCALE);
    let written = png.is_ok_and(write);
    host.finish_layer_clipboard_write(CopyAsFormat::Png, written, now());
    Some(written)
}

fn write_image(png: Vec<u8>) -> bool {
    let data = NSData::from_vec(png);
    // The desktop event loop runs this on the AppKit thread. The type is
    // AppKit's immutable global and all objects are live through the write.
    unsafe {
        let formats = NSArray::arrayWithObject(NSPasteboardTypePNG);
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.declareTypes_owner(&formats, None);
        pasteboard.setData_forType(Some(&data), NSPasteboardTypePNG)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::editor_ui_state::editor_menus::PendingLayerPngCopy;
    use op_editor_core::{EditorState, NodeId};

    #[test]
    fn selected_png_reaches_the_native_adapter_as_bytes_with_no_sibling() {
        let fixture = include_str!("../../../docs/testing/fixtures/layer-copy-png.op");
        let doc = op_pen_loader::load_canonical(fixture).unwrap().value;
        let mut host = WidgetHostNative::new();
        host.install_imported_state(EditorState::from_document(doc.clone()));
        let epoch = host.document_epoch();
        let state = host.editor_state_mut();
        let id = NodeId::new("png-ellipse");
        state.set_single_selection(id.clone());
        let view = state.viewport;
        state.editor_ui.editor_menus.pending_layer_png_copy = Some(PendingLayerPngCopy {
            id,
            epoch,
            revision: state.document_revision(),
            page: state.ui.active_page_index,
        });
        assert_eq!(
            deliver(
                &mut host,
                |bytes| {
                    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
                    if let Some(output) = std::env::var_os("OPENPENCIL_R22_NATIVE_PNG") {
                        std::fs::write(output, &bytes).unwrap();
                    }
                    let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&bytes))
                        .expect("real PNG image from the selected-node exporter");
                    assert_eq!((image.width(), image.height()), (192, 128));
                    let info = skia_safe::ImageInfo::new(
                        image.dimensions(),
                        skia_safe::ColorType::RGBA8888,
                        skia_safe::AlphaType::Unpremul,
                        None,
                    );
                    let stride = 192 * 4;
                    let mut rgba = vec![0u8; stride * 128];
                    assert!(image.read_pixels(
                        &info,
                        &mut rgba,
                        stride,
                        (0, 0),
                        skia_safe::image::CachingHint::Allow
                    ));
                    assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
                    let middle = stride * 64 + 96 * 4;
                    assert_eq!(&rgba[middle..middle + 4], &[204, 204, 204, 255]);
                    assert!(rgba.chunks_exact(4).all(|p| p[3] == 0 || p[0] == p[1]));
                    true
                },
                || 100
            ),
            Some(true)
        );
        assert_eq!(
            deliver(&mut host, |_| panic!("drained twice"), || 100),
            None
        );
        let state = host.editor_state();
        assert_eq!(state.doc, doc);
        assert_eq!(state.viewport, view);
        assert!(!state.history.can_undo() && !state.is_dirty());
        assert_eq!(
            state
                .editor_ui
                .editor_menus
                .copy_feedback
                .frames(500, false)
                .next()
                .map(|frame| frame.format),
            Some(CopyAsFormat::Png)
        );
    }
}
