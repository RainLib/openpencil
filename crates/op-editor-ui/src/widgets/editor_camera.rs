//! Professional zoom uses the space between the tool rail and Inspector.
//! The floating top and bottom bars do not move its vertical centre.

use super::{editor_workspace, host_canvas_geometry as geometry, TOOLBAR_WIDTH};
use crate::{Point2D, Rect};
use op_editor_core::{viewport::ZoomRange, EditorState};

const FIT_PADDING: f32 = 40.0;

fn professional_band(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    if !editor_workspace::active(state) {
        return None;
    }
    let band = editor_workspace::EditorWorkspaceLayout::canvas(state, w, h);
    // Even the short Scale Inspector leaves the same horizontal camera band.
    // Its bottom-dock layout is independent.
    let right = band.origin.x + band.size.x;
    // The tool rail has the same horizontal insets with or without the sidebar.
    let gutter = if geometry::toolbar_fits(band.size.x) {
        TOOLBAR_WIDTH + geometry::TOOLBAR_INSET_X * 2.0
    } else {
        0.0
    };
    let left = (band.origin.x + gutter).min(right);
    let stage = editor_workspace::EditorWorkspaceLayout::stage(state, w, h);
    Some(Rect::xywh(left, 0.0, right - left, stage.size.y))
}

pub(super) fn centre(state: &EditorState, w: f32, h: f32) -> Point2D {
    if let Some(band) = professional_band(state, w, h) {
        let (x, y) = geometry::canvas_origin(state);
        band.origin + band.size * 0.5 - Point2D::new(x, y)
    } else {
        geometry::canvas_centre_local(state, w, h)
    }
}

pub(super) fn fit(state: &mut EditorState, bounds: Rect, w: f32, h: f32) -> bool {
    let Some(band) = professional_band(state, w, h) else {
        return false;
    };
    if bounds.size.x > 0.0 && bounds.size.y > 0.0 && band.size.x > 0.0 && band.size.y > 0.0 {
        state.editor_ui.slide_camera = None;
        state.viewport.fit_to_in_range(
            bounds,
            band.size.x,
            band.size.y,
            FIT_PADDING,
            ZoomRange::PROFESSIONAL,
        );
        let (x, y) = geometry::canvas_origin(state);
        state.viewport.pan(band.origin.x - x, band.origin.y - y);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::Viewport;

    #[test]
    fn professional_camera_centres_clear_of_the_tool_rail_and_ignores_floating_bars() {
        let mut state = EditorState::new();
        state.editor_ui.sidebar_open = false;
        assert_eq!(centre(&state, 1298.0, 1029.0), Point2D::new(675.0, 514.5));
        assert_eq!(centre(&state, 1024.0, 768.0), Point2D::new(538.0, 384.0));
        state.editor_ui.sidebar_open = true;
        assert_eq!(centre(&state, 1298.0, 1029.0), Point2D::new(868.0, 514.5));
    }

    #[test]
    fn professional_explicit_fit_uses_forty_pixel_margins_without_a_one_x_ceiling() {
        let mut state = EditorState::new();
        state.editor_ui.sidebar_open = false;
        let bounds = Rect::xywh(100.0, 50.0, 22.0, 14.0);
        assert!(fit(&mut state, bounds, 1298.0, 1029.0));
        assert_eq!(state.viewport.zoom, 53.0);
        let at_centre = state.viewport.to_document(centre(&state, 1298.0, 1029.0));
        assert!((at_centre - (bounds.origin + bounds.size * 0.5)).length() < 0.005);
        state.editor_ui.preview.mode = true;
        state.viewport = Viewport::IDENTITY;
        assert!(!fit(&mut state, bounds, 1298.0, 1029.0));
        assert_eq!(state.viewport, Viewport::IDENTITY);
    }
}
