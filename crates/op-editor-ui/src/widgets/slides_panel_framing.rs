//! The editor camera after activating a Slides row. This is not the
//! presentation camera, and never edits the document or its history.

use op_editor_core::editor_ui_state::slide_camera::{SlideCamera, SlideEscape};
use op_editor_core::{EditorState, NodeId, PropertyTab, SlidesPanelTarget, Viewport};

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
            frame_board(state, scene, &chip.id, index, (w, h), framing);
        }
    }
}

fn frame_board(
    state: &mut EditorState,
    scene: &LayoutScene,
    board_id: &str,
    row: usize,
    (w, h): (f32, f32),
    framing: SlideFraming,
) {
    state.editor_ui.slide_camera = None;
    if framing == SlideFraming::KeyboardSelection {
        // Fit the work area that accepted the key. A first selection
        // exposes the Inspector after the fit, not before it.
        let target = selection_aperture(state, w, h, state.right_rail_visible())
            .zip(board_bounds(scene, board_id))
            .map(|(fit, bounds)| camera_in(state, bounds, fit));
        state.set_single_selection(NodeId::new(board_id));
        if let Some(target) = target {
            state.viewport = target;
            return;
        }
    }
    if let SlideFraming::PointerSelection { reselect } = framing {
        if let Some(fit) = selection_aperture(state, w, h, true) {
            let Some(bounds) = board_bounds(scene, board_id) else {
                return;
            };
            let target = camera_in(state, bounds, fit);
            // A running Deck handoff is a different camera owner. Retain
            // the existing explicit row-fit there instead of layering a tween.
            if state.editor_ui.reduced_motion || state.editor_ui.preview.deck_handoff.is_some() {
                state.viewport = target;
            } else {
                state.editor_ui.slide_camera = SlideCamera::begin(
                    state,
                    NodeId::new(board_id),
                    row,
                    (w, h),
                    bounds,
                    target,
                    reselect,
                );
            }
            return;
        }
    }
    host_overlay_geometry::zoom_to_fit_node(state, scene, board_id, w, h);
}

fn board_bounds(scene: &LayoutScene, id: &str) -> Option<Rect> {
    let bounds = scene.active_page()?.find(id)?.aggregate_bounds();
    (bounds.size.x > 0.0 && bounds.size.y > 0.0).then_some(bounds)
}

fn camera_in(state: &EditorState, bounds: Rect, fit: Rect) -> Viewport {
    let mut camera = state.viewport;
    camera.fit_to(bounds, fit.size.x, fit.size.y, 0.0);
    let (x, y) = geometry::canvas_origin(state);
    camera.pan(fit.origin.x - x, fit.origin.y - y);
    camera
}

fn selection_aperture(
    state: &EditorState,
    w: f32,
    h: f32,
    reserve_inspector: bool,
) -> Option<Rect> {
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
    let right = if reserve_inspector {
        geometry::property_panel_rect(state, w, h).origin.x
    } else {
        band.origin.x + band.size.x
    };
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

pub fn sample_camera(state: &mut EditorState, size: (f32, f32), now: u64) {
    let Some(mut track) = state.editor_ui.slide_camera.take() else {
        return;
    };
    if !editor_workspace::active(state) || !track.owns(state, size) {
        return;
    }
    let (pose, finished) = track.paint(now, state.editor_ui.reduced_motion);
    state.viewport = pose;
    state.editor_ui.slide_camera = (!finished).then_some(track);
}

/// An actual canvas press uses the painted camera. A press captured by
/// neighboring chrome must not cancel a fit on the way through.
pub fn claim_canvas_press(host: &mut impl NavigationHost, x: f32, y: f32, w: f32, h: f32) -> bool {
    let state = host.navigation_state();
    if !geometry::over_canvas(state, x, y, w, h) {
        return false;
    }
    state.editor_ui.slide_camera = None;
    true
}

/// Guard just the existing clear-selection rung. Menu, editing and
/// presentation Escape actions still run through their own tiers first.
pub fn owns_row_escape(state: &EditorState, size: (f32, f32), now: u64) -> bool {
    editor_workspace::active(state)
        && state.editor_ui.slide_camera.as_ref().is_some_and(|track| {
            track.owns(state, size)
                && state.editor_ui.slides_panel.focus == Some(SlidesPanelTarget::Slide(track.row))
                && track.escape(now, state.editor_ui.reduced_motion).is_some()
        })
}

pub fn escape_selection(host: &mut impl NavigationHost) -> bool {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    if !owns_row_escape(state, (w, h), now) {
        return op_editor_core::host_escape_transitions::escape_selection(state);
    }
    let Some(mut track) = state.editor_ui.slide_camera.take() else {
        return false;
    };
    let action = track.escape(now, state.editor_ui.reduced_motion);
    state.deselect_all();
    match action {
        Some(SlideEscape::Settle) => state.viewport = track.target(),
        Some(SlideEscape::Reveal) => {
            if let Some(fit) = selection_aperture(state, w, h, false) {
                let target = camera_in(state, track.bounds, fit);
                track.reveal(target, now);
                state.editor_ui.slide_camera = Some(track);
            }
        }
        Some(SlideEscape::KeepPose) | None => {}
    }
    true
}
