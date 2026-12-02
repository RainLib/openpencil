//! Bind the mounted CanvasKit frame to the ordinary Play scene, not its chrome.

use op_editor_ui::RenderBackend;
use op_preview_core::PlayCanvasSceneTarget;

use super::{paint_editor_canvas_with_pen, CanvasKitBackend};
use crate::{bundled_library::Mode, widget_host::WidgetHost};

pub(crate) struct WebPlayCanvasTarget<'a>(pub &'a mut dyn RenderBackend);

impl PlayCanvasSceneTarget for WebPlayCanvasTarget<'_> {
    fn backend_mut(&mut self) -> &mut dyn RenderBackend {
        &mut *self.0
    }

    fn paint_scene_content(&mut self, zoom: f32, paint: &mut dyn FnMut(&mut dyn RenderBackend)) {
        // The shared session has already clipped the stage. The existing
        // ports check this exact mounted target and use its DPR with this zoom.
        paint_editor_canvas_with_pen(self.0, zoom, paint);
    }

    fn paint_fade_scene_content(
        &mut self,
        zoom: f32,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) {
        // The shared transition owns this layer's clip and clock. The Pen
        // painters rebind as needed for its compatible color captures.
        paint_editor_canvas_with_pen(self.0, zoom, paint);
    }
}

pub(crate) fn paint_mounted_host(
    backend: &mut CanvasKitBackend,
    host: &mut WidgetHost,
    mode: Mode,
    w: f32,
    h: f32,
) {
    if host.is_preview_active() && (mode.library() || !host.is_ordinary_play_canvas()) {
        host.paint_dyn(backend, w, h);
    } else {
        // This only identifies the root. Neither painter is installed until
        // the editor or Play explicitly enters its scene content callback.
        backend.paint_mounted_editor(|root| host.paint_dyn(root, w, h));
    }
}
