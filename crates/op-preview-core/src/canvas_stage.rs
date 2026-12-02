//! The ordinary Canvas stage can bind a host's exact scene target without
//! changing the existing bare renderer used by other Play outputs.

use crate::PreviewSession;
use op_editor_core::Viewport;
use op_editor_ui::{Rect, RenderBackend};

/// Paint Canvas content with the camera selected by Preview. The clip and
/// focus caret use `backend_mut` outside any host content scope.
pub trait PlayCanvasSceneTarget {
    fn backend_mut(&mut self) -> &mut dyn RenderBackend;

    /// For settled Canvas content, invoke `paint` exactly once on the same
    /// target as `backend_mut`, with the stage clip already installed.
    /// `zoom` does not include device DPR.
    fn paint_scene_content(&mut self, _zoom: f32, paint: &mut dyn FnMut(&mut dyn RenderBackend)) {
        paint(self.backend_mut());
    }

    /// Opt in to a scope for one routed Canvas Fade layer at its actual fit
    /// (before DPR). As with settled content, invoke `paint` exactly once on
    /// the same target with its clip already installed. Each layer owns its
    /// shader clock sample. The default intentionally keeps the bare Fade
    /// behavior even if the host has opted in to settled content.
    fn paint_fade_scene_content(
        &mut self,
        _zoom: f32,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) {
        paint(self.backend_mut());
    }
}

pub(crate) struct BareTarget<'a>(pub(crate) &'a mut dyn RenderBackend);

impl PlayCanvasSceneTarget for BareTarget<'_> {
    fn backend_mut(&mut self) -> &mut dyn RenderBackend {
        &mut *self.0
    }
}

impl PreviewSession {
    /// Paint the live design page with runtime values and the focus caret.
    /// `canvas_region` is the output clip and the origin for pan and zoom.
    pub fn paint_scene(
        &self,
        backend: &mut dyn RenderBackend,
        canvas_region: Rect,
        pan: (f32, f32),
        zoom: f32,
        now_ms: u64,
    ) {
        self.paint_scene_for_output(backend, canvas_region, pan, zoom, now_ms, false);
    }

    pub(crate) fn paint_scene_for_output(
        &self,
        backend: &mut dyn RenderBackend,
        canvas_region: Rect,
        pan: (f32, f32),
        zoom: f32,
        now_ms: u64,
        editor_play: bool,
    ) {
        self.paint_scene_on_target(
            &mut BareTarget(backend),
            canvas_region,
            pan,
            zoom,
            now_ms,
            editor_play,
        );
    }

    /// Host entry for the ordinary editor Play Canvas. Uses the same
    /// geometry, shader clock and runtime overlay as the bare entry.
    pub fn paint_editor_canvas_scene(
        &self,
        target: &mut dyn PlayCanvasSceneTarget,
        stage: Rect,
        camera: Viewport,
        now_ms: u64,
    ) {
        self.paint_scene_on_target(
            target,
            stage,
            (camera.pan_x, camera.pan_y),
            camera.zoom,
            now_ms,
            true,
        );
    }
}
