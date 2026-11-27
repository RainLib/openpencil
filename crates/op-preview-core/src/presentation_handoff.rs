//! Geometry between the live Deck and the actual editor canvas. Returning
//! never keeps the PreviewSession or presentation controls alive.

use crate::PreviewSession;
use op_editor_core::{deck_camera_handoff::DeckCameraHandoff, EditorState, NodeId, Viewport};
use op_editor_ui::{
    layout_scene::LayoutScene,
    widgets::{host_canvas_geometry, host_overlay_geometry},
    Point2D, Rect,
};

pub struct DeckExit {
    pub from: Option<Viewport>,
    pub editor_board: Option<(String, bool)>,
}

pub(crate) struct DeckLaunch {
    pub index: usize,
    pub reframe_same: bool,
}

/// A single selected top-level board is an explicit start on the measured
/// desktop Deck surfaces. With nothing selected, use OpenPencil's existing
/// camera-centre convention. Descendants, multi-selection and touch retain
/// their old entry and return policy.
pub(crate) fn deck_launch(
    state: &EditorState,
    session: &PreviewSession,
    canvas_size: (f32, f32),
) -> Option<DeckLaunch> {
    if state.editor_ui.touch_chrome() {
        return None;
    }
    let boards = state.preview_slideshow()?.boards();
    if state.selection.set.len() == 1 {
        let index = boards
            .iter()
            .position(|id| id == state.selection.anchor.as_str())?;
        session.root_scene_rect(&boards[index])?;
        return Some(DeckLaunch {
            index,
            reframe_same: false,
        });
    }
    if !state.selection.set.is_empty() || state.viewport.zoom <= 0.0 {
        return None;
    }

    let view = state.viewport;
    let center = (Point2D::new(canvas_size.0, canvas_size.1) * 0.5
        - Point2D::new(view.pan_x, view.pan_y))
        / view.zoom;
    let index = boards
        .iter()
        .enumerate()
        .filter_map(|(index, id)| {
            let rect = session.root_scene_rect(id)?;
            let delta = rect.origin + rect.size * 0.5 - center;
            let distance = delta.length_squared();
            distance.is_finite().then_some((index, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))?
        .0;
    Some(DeckLaunch {
        index,
        reframe_same: true,
    })
}

fn editor_screen_camera(state: &EditorState) -> Viewport {
    let (x, y) = host_canvas_geometry::canvas_origin(state);
    Viewport {
        pan_x: x + state.viewport.pan_x,
        pan_y: y + state.viewport.pan_y,
        zoom: state.viewport.zoom,
    }
}

pub fn project_board(camera: Viewport, board: Rect) -> Rect {
    Rect {
        origin: Point2D::new(camera.pan_x, camera.pan_y) + board.origin * camera.zoom,
        size: board.size * camera.zoom,
    }
}

/// Re-entering from the moving editor samples that camera, not the settled
/// one. The track never overwrites the canonical editor pan or zoom.
pub fn entry_source(state: &EditorState, now_ms: u64) -> Viewport {
    let settled = editor_screen_camera(state);
    state
        .editor_ui
        .preview
        .deck_handoff
        .filter(|track| return_valid(state, *track) && !state.editor_ui.reduced_motion)
        .map_or(settled, |track| track.current(settled, now_ms))
}

/// Called after normal teardown, with the true editor layout/selection in
/// force. The editor's own frame-to-fit command is shared with its rail.
pub fn return_to_editor(
    state: &mut EditorState,
    scene: &LayoutScene,
    exit: DeckExit,
    w: f32,
    h: f32,
    now_ms: u64,
) {
    if let Some((board, reframe)) = exit.editor_board {
        let exists = scene
            .active_page()
            .and_then(|page| page.find(&board))
            .is_some();
        if exists {
            state.set_single_selection(NodeId::new(&board));
            if reframe {
                host_overlay_geometry::zoom_to_fit_node(state, scene, &board, w, h);
            }
        }
    }
    let target = editor_screen_camera(state);
    if let Some(from) = exit
        .from
        .filter(|from| *from != target && !state.editor_ui.reduced_motion)
    {
        let mut track = DeckCameraHandoff::return_to_editor(from, now_ms, state);
        track.retarget(target, now_ms);
        state.editor_ui.preview.deck_handoff = Some(track);
    }
}

fn return_valid(state: &EditorState, track: DeckCameraHandoff) -> bool {
    !state.editor_ui.preview.mode && track.matches_editor(state)
}

/// Reproject the live editor widget for this frame only. Hit-test, selection
/// and file state still own the settled editor viewport. A real edit, page
/// swap or manual zoom stops the paint-only handoff instead of overwriting it.
pub fn editor_paint_camera(
    state: &mut EditorState,
    canvas_origin: Point2D,
    now_ms: u64,
) -> Option<Viewport> {
    let mut track = state
        .editor_ui
        .preview
        .deck_handoff
        .filter(|track| track.is_returning())?;
    if state.editor_ui.reduced_motion || track.is_finished(now_ms) || !return_valid(state, track) {
        state.editor_ui.preview.deck_handoff = None;
        return None;
    }
    let target = editor_screen_camera(state);
    track.retarget(target, now_ms);
    state.editor_ui.preview.deck_handoff = Some(track);
    let camera = track.sample(target, now_ms);
    Some(Viewport {
        pan_x: camera.pan_x - canvas_origin.x,
        pan_y: camera.pan_y - canvas_origin.y,
        zoom: camera.zoom,
    })
}

/// A canvas press during the return settles the view before it can target
/// an object at an invisible coordinate. Editor chrome and keys are live.
pub fn settle_for_canvas_press(state: &mut EditorState, now_ms: u64) -> bool {
    let Some(track) = state
        .editor_ui
        .preview
        .deck_handoff
        .filter(|track| track.is_returning())
    else {
        return false;
    };
    state.editor_ui.preview.deck_handoff = None;
    return_valid(state, track) && !state.editor_ui.reduced_motion && !track.is_finished(now_ms)
}
