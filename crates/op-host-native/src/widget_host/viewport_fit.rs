//! Public viewport-fit adapter for desktop and mobile host lifecycle changes.

use super::WidgetHostNative;
use op_editor_core::{viewport::ZoomRange, EditorState, PenNodeExt, Viewport};
use op_editor_ui::widgets::host_canvas_geometry::{canvas_origin, usable_canvas_rect};
use op_editor_ui::Point2D;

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
        let Some(viewport) = bundled_catalog_viewport(&self.editor_state, viewport_w, viewport_h)
        else {
            return false;
        };
        self.editor_state.editor_ui.slide_camera = None;
        self.editor_state.viewport = viewport;
        self.mark_dirty();
        true
    }
}

fn bundled_catalog_viewport(state: &EditorState, width: f32, height: f32) -> Option<Viewport> {
    if !state.is_bundled_library() || !state.editor_ui.professional_canvas_visible() {
        return None;
    }
    let root = state
        .active_children()
        .iter()
        .find(|node| node.id_str() == "starter-catalog")?;
    let data = root
        .children()?
        .iter()
        .find(|node| node.id_str() == "cat-data")?;
    let world = Point2D::new(
        (root.base().x? + data.base().x?) as f32,
        (root.base().y? + data.base().y?) as f32,
    );
    let lane_width = data.width_px()? as f32;
    let band = usable_canvas_rect(state, width, height);
    if !world.is_finite()
        || !lane_width.is_finite()
        || lane_width <= 0.0
        || !band.size.is_finite()
        || band.size.min_element() < 64.0
    {
        return None;
    }
    // The reference lane starts 70 px beyond the left dock and 26.5 px
    // below the top band. On narrow windows fit only the first lane.
    let inset = Point2D::new((band.size.x * 0.20).min(70.0), 26.5);
    let zoom =
        ZoomRange::PROFESSIONAL.clamp(0.4_f32.min((band.size.x - inset.x - 12.0) / lane_width));
    let (x, y) = canvas_origin(state);
    let pan = band.origin + inset - Point2D::new(x, y) - world * zoom;
    pan.is_finite().then_some(Viewport {
        pan_x: pan.x,
        pan_y: pan.y,
        zoom,
    })
}
