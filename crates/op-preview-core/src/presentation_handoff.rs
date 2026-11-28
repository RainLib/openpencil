//! Geometry between the live Deck and the actual editor canvas. Returning
//! never keeps the PreviewSession or presentation controls alive.

use crate::PreviewSession;
use op_editor_core::{
    deck_camera_handoff::DeckCameraHandoff, preview_slideshow::DeckReturnCamera, EditorState,
    NodeId, Viewport,
};
use op_editor_ui::{
    layout_scene::LayoutScene,
    widgets::{editor_workspace, host_canvas_geometry, host_overlay_geometry, TOOLBAR_WIDTH},
    Point2D, Rect,
};

pub struct DeckEntry {
    pub(crate) from: Viewport,
    unselected_center: Option<Point2D>,
}

pub struct DeckExit {
    pub from: Option<Viewport>,
    pub editor_board: Option<(String, DeckReturnCamera)>,
}

pub(crate) struct DeckLaunch {
    pub index: usize,
    pub unselected: bool,
}

/// A single selected top-level board is an explicit start on the measured
/// desktop Deck surfaces. Otherwise, rank all boards by centre distance
/// from the editor's working band, even if none are currently visible.
pub(crate) fn deck_launch(
    state: &EditorState,
    session: &PreviewSession,
    canvas_size: (f32, f32),
    entry: &DeckEntry,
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
            unselected: false,
        });
    }
    if !state.selection.set.is_empty() || state.viewport.zoom <= 0.0 {
        return None;
    }

    let center = entry.unselected_center.unwrap_or_else(|| {
        state
            .viewport
            .to_document(Point2D::new(canvas_size.0, canvas_size.1) * 0.5)
    });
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
        unselected: true,
    })
}

fn working_band(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    if !editor_workspace::active(state) {
        return None;
    }
    let mut band = host_canvas_geometry::usable_canvas_rect(state, w, h);
    if host_canvas_geometry::toolbar_fits(band.size.x) {
        let gutter = TOOLBAR_WIDTH + 2.0 * host_canvas_geometry::TOOLBAR_INSET_X;
        band.origin.x += gutter;
        band.size.x -= gutter;
    }
    (band.size.x > 0.0 && band.size.y > 0.0).then_some(band)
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

/// Measure the editor before Deck hides the rails. An interrupted camera
/// handoff still starts from the current painted pose, not its target.
pub fn deck_entry(state: &EditorState, (w, h): (f32, f32), now_ms: u64) -> DeckEntry {
    let settled = editor_screen_camera(state);
    let from = state
        .editor_ui
        .preview
        .deck_handoff
        .filter(|track| return_valid(state, *track) && !state.editor_ui.reduced_motion)
        .map_or(settled, |track| track.current(settled, now_ms));
    let unselected_center = working_band(state, w, h).map(|band| {
        settled.to_document(Point2D::new(
            band.origin.x + band.size.x * 0.5,
            stage_mid_y(state, w, h),
        ))
    });
    DeckEntry {
        from,
        unselected_center,
    }
}

fn stage_mid_y(state: &EditorState, w: f32, h: f32) -> f32 {
    editor_workspace::EditorWorkspaceLayout::stage(state, w, h)
        .size
        .y
        * 0.5
}

fn preserve_composition(
    state: &mut EditorState,
    before: Rect,
    bounds: Rect,
    w: f32,
    h: f32,
) -> bool {
    let Some(after) = working_band(state, w, h) else {
        return false;
    };
    let old = editor_screen_camera(state);
    let y = stage_mid_y(state, w, h);
    let anchor = old.to_document(Point2D::new(before.origin.x, y));
    let zoom = (old.zoom * (after.size.x / before.size.x).min(1.0))
        .clamp(Viewport::MIN_ZOOM, Viewport::MAX_ZOOM);
    let pan = Point2D::new(after.origin.x, y) - anchor * zoom;
    let camera = Viewport {
        pan_x: pan.x,
        pan_y: pan.y,
        zoom,
    };
    let board = project_board(camera, bounds);
    let min = board.origin.max(after.origin);
    let max = (board.origin + board.size).min(after.origin + after.size);
    if max.x <= min.x || max.y <= min.y || !pan.is_finite() {
        // If the resulting composition has no usable part of the board,
        // keep the existing fit-to-edit behavior instead of a blank editor.
        return false;
    }
    let (x, y) = host_canvas_geometry::canvas_origin(state);
    state.viewport = Viewport {
        pan_x: camera.pan_x - x,
        pan_y: camera.pan_y - y,
        zoom,
    };
    true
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
    if let Some((board, policy)) = exit.editor_board {
        let bounds = scene
            .active_page()
            .and_then(|page| page.find(&board))
            .map(|node| node.aggregate_bounds());
        if let Some(bounds) = bounds {
            let before = (policy == DeckReturnCamera::PreserveComposition)
                .then(|| working_band(state, w, h))
                .flatten();
            state.set_single_selection(NodeId::new(&board));
            if policy != DeckReturnCamera::Keep
                && !before.is_some_and(|band| preserve_composition(state, band, bounds, w, h))
            {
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
