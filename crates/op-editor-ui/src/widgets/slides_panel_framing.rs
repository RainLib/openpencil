//! The editor camera after activating a Slides row. This is not the
//! presentation camera, and does not change the selection or the document.

use op_editor_core::{EditorState, PropertyTab};

use crate::{layout_scene::LayoutScene, Rect};

use super::{
    deck_boards::BoardChip,
    editor_navigation_host::NavigationHost,
    editor_workspace, host_canvas_geometry as geometry, host_overlay_geometry,
    missing_fonts_notice,
    slides_panel_flow::{SlideFraming, SlidesRelease},
};

pub fn frame_activated_board(
    host: &mut impl NavigationHost,
    outcome: SlidesRelease,
    chips: &[BoardChip],
    (w, h): (f32, f32),
) {
    if let SlidesRelease::Activate { index, framing } = outcome {
        if let Some(chip) = chips.get(index) {
            let (state, scene) = host.navigation_scene();
            frame_board(state, scene, &chip.id, w, h, framing);
        }
    }
}

fn frame_board(
    state: &mut EditorState,
    scene: &LayoutScene,
    board_id: &str,
    w: f32,
    h: f32,
    framing: SlideFraming,
) {
    if framing == SlideFraming::PointerSelection {
        if let Some(fit) = selection_aperture(state, w, h) {
            let Some(bounds) = scene
                .active_page()
                .and_then(|page| page.find(board_id))
                .map(|node| node.aggregate_bounds())
                .filter(|bounds| bounds.size.x > 0.0 && bounds.size.y > 0.0)
            else {
                return;
            };
            state.viewport.fit_to(bounds, fit.size.x, fit.size.y, 0.0);
            let (x, y) = geometry::canvas_origin(state);
            state.viewport.pan(fit.origin.x - x, fit.origin.y - y);
            return;
        }
    }
    host_overlay_geometry::zoom_to_fit_node(state, scene, board_id, w, h);
}

fn selection_aperture(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    if !editor_workspace::active(state)
        || editor_workspace::sidebar_fraction(state) < 1.0
        || state.editor_ui.effective_property_tab() != PropertyTab::Design
        || geometry::motion_timeline_rect(state, w, h).is_some()
    {
        return None;
    }
    let band = geometry::usable_canvas_rect(state, w, h);
    if missing_fonts_notice::fit_canvas_rect(state, w, h) != band {
        return None;
    }
    // Reserve the Design Inspector's expanded edge even when its
    // disclosure is collapsed. Selecting another slide doesn't reveal it.
    let right = geometry::property_panel_rect(state, w, h).origin.x;
    if !geometry::toolbar_fits(right - band.origin.x) {
        return None;
    }
    let tools = geometry::toolbar_rect(state, 0.0, w, h);
    let left = tools.origin.x + tools.size.x + editor_workspace::INSET;
    // Stable pixel bounds of width- and height-limited boards in anonymous
    // reference drafts. The vertical margin is relative to the full stage,
    // not the under-header usable canvas (see the R69 replay).
    const X_MARGIN: f32 = 40.0;
    const Y_MARGIN: f32 = 98.0;
    let width = right - left - 2.0 * X_MARGIN;
    let height = h - 2.0 * Y_MARGIN;
    (width > 0.0 && height > 0.0).then(|| Rect::xywh(left + X_MARGIN, Y_MARGIN, width, height))
}
