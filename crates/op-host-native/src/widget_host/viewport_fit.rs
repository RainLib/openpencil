//! Public viewport-fit adapter for desktop and mobile host lifecycle changes.

use super::WidgetHostNative;
use op_editor_ui::widgets::bundled_catalog;

impl WidgetHostNative {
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

    pub fn fit_content_to_viewport(&mut self, viewport_w: f32, viewport_h: f32) {
        // Ordinary Works shows one board. A post-load or resize fit must not
        // undo the reader camera by framing the entire multi-board canvas.
        if self.works_reader_visible() {
            self.frame_reader_board(viewport_w, viewport_h);
        } else {
            self.zoom_to_fit(viewport_w, viewport_h);
        }
    }

    /// Open on the bundled component lane rather than shrinking the entire
    /// tall document. Only the fresh library mount calls this. Tab switching,
    /// explicit Fit, and editable copies keep their ordinary camera behavior.
    pub fn focus_bundled_catalog(&mut self, viewport_w: f32, viewport_h: f32) -> bool {
        let Some(viewport) =
            bundled_catalog::opening_viewport(&self.editor_state, viewport_w, viewport_h)
        else {
            return false;
        };
        self.editor_state.editor_ui.slide_camera = None;
        self.editor_state.viewport = viewport;
        self.mark_dirty();
        true
    }
}
