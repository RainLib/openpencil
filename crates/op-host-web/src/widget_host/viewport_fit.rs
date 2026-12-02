//! Active-page viewport fitting shared by page-navigation entry points.

use super::WidgetHost;

impl WidgetHost {
    #[cfg(feature = "canvaskit")]
    pub(crate) fn canvas_centre_doc_point(&self, w: f32, h: f32) -> op_editor_core::Point2D {
        op_editor_ui::widgets::host_canvas_geometry::canvas_centre_doc_point(
            &self.editor_state,
            w,
            h,
        )
    }

    pub(crate) fn place_imported_selection(&mut self, w: f32, h: f32) {
        op_editor_ui::widgets::editor_workspace::place_imported_selection(
            &mut self.editor_state,
            w,
            h,
        );
    }

    #[cfg(feature = "canvaskit")]
    pub(crate) fn anchor_initial_document_in_canvas(&mut self, w: f32, h: f32) {
        let state = &mut self.editor_state;
        if state.viewport == op_editor_core::Viewport::IDENTITY
            && op_editor_ui::widgets::editor_workspace::active(state)
        {
            // The first bound file is visible at 100%. Later sync patches
            // must not change the pan the user already established.
            let canvas =
                op_editor_ui::widgets::host_canvas_geometry::usable_canvas_rect(state, w, h);
            state.viewport.pan(canvas.origin.x, canvas.origin.y);
        }
    }
    /// Rebuild the newly-active page scene before deriving its fit. Page
    /// navigation must use this helper instead of calling `zoom_to_fit`
    /// immediately after mutating `editor_state`, otherwise the lazy scene
    /// gate can still expose the previously painted page's bounds.
    pub(in crate::widget_host) fn fit_active_page_after_switch(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        self.mark_dirty();
        self.zoom_to_fit(viewport_w, viewport_h);
    }
}
