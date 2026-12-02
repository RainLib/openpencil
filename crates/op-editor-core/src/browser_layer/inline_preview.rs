use super::{
    browser_ui, browser_ui_mut, draft, interactive_canvas_available, selected_slot,
    selected_target, BrowserSource, BrowserTarget, EditorState, NodeId, Point2D, Tool,
};

#[derive(Debug, PartialEq, Eq)]
pub struct InlineActivation {
    pub source: BrowserSource,
    pub fit: bool,
}

const BODY_DOUBLE_PRESS_MS: u64 = 300;

pub fn same_canvas_body_point(first: Point2D, next: Point2D) -> bool {
    (next - first).length_squared() <= 16.0
}

pub fn set_inline_capability(state: &mut EditorState, available: bool) {
    let ui = browser_ui_mut(state);
    ui.inline_available = available;
    if !available {
        ui.inline_active = false;
        ui.inline_pending = None;
        ui.inline_body_press = None;
        ui.inline_body_tap = None;
    }
}

pub fn inline_capable(state: &EditorState) -> bool {
    browser_ui(state).inline_available
}

pub fn set_inline_active(state: &mut EditorState, active: bool) {
    let ui = browser_ui_mut(state);
    ui.inline_active = active && ui.inline_available;
}

pub fn inline_active(state: &EditorState) -> bool {
    browser_ui(state).inline_active
}

fn inline_target(state: &EditorState) -> Option<BrowserTarget> {
    if !inline_capable(state) || !interactive_canvas_available(state) || draft(state).is_some() {
        return None;
    }
    let slot = selected_slot(state)?;
    selected_target(state).filter(|target| target.node == slot.base.id)
}

pub fn can_preview_inline(state: &EditorState) -> bool {
    inline_target(state).is_some()
}

/// Explicit expansion may fit the camera. A body click browses in place.
pub fn request_inline_preview(state: &mut EditorState) -> bool {
    request_inline(state, true)
}

fn request_inline(state: &mut EditorState, fit: bool) -> bool {
    let target = inline_target(state).map(|target| (target, fit));
    let requested = target.is_some();
    let ui = browser_ui_mut(state);
    ui.inline_pending = target;
    ui.inline_body_press = None;
    ui.inline_body_tap = None;
    if requested {
        state.editor_ui.last_canvas_click = None;
    }
    requested
}

pub fn request_inline_for_canvas_hit(state: &mut EditorState, hit: &NodeId) -> bool {
    // Legacy marker rectangles use the generic press resolver. Authored
    // Browser nodes accept completed double-clicks, excluding grip drags.
    hit == &state.selection.anchor
        && selected_slot(state).is_some_and(|slot| !super::is_authored(slot))
        && request_inline_preview(state)
}

pub fn take_inline_preview_request(state: &mut EditorState) -> Option<BrowserSource> {
    Some(take_inline_preview_activation(state)?.source)
}

pub fn take_inline_preview_activation(state: &mut EditorState) -> Option<InlineActivation> {
    let (request, fit) = browser_ui_mut(state).inline_pending.take()?;
    if state.editor_ui.editor_navigation.view.is_some() {
        return None;
    }
    inline_target(state)?;
    Some(InlineActivation {
        source: request.resolve(state)?,
        fit,
    })
}

pub fn clear_canvas_body_press(state: &mut EditorState) {
    browser_ui_mut(state).inline_body_press = None;
}

pub fn cancel_canvas_body_press(state: &mut EditorState) {
    let ui = browser_ui_mut(state);
    ui.inline_body_press = None;
    ui.inline_body_tap = None;
}

pub fn arm_canvas_body_press(state: &mut EditorState, id: &NodeId, point: Point2D, now: u64) {
    if state.tool == Tool::Select
        && id == &state.selection.anchor
        && selected_slot(state).is_some_and(super::is_authored)
        && browser_ui(state).inline_pending.is_none()
    {
        if let Some(target) = inline_target(state) {
            browser_ui_mut(state).inline_body_press = Some((point, now, target));
        }
    }
}

pub fn release_canvas_body_press(state: &mut EditorState, now: u64) -> bool {
    let ui = browser_ui_mut(state);
    let previous = ui.inline_body_tap.take();
    let Some((point, pressed_at, target)) = ui.inline_body_press.take() else {
        return false;
    };
    if state.tool != Tool::Select || inline_target(state).as_ref() != Some(&target) {
        return false;
    }
    // Mount the interactive webpage only after the entire gesture has ended.
    // Its second mouse-down must never activate a control underneath the pointer.
    if previous.is_some_and(|(last, at, prior_target)| {
        prior_target == target
            && pressed_at.saturating_sub(at) < BODY_DOUBLE_PRESS_MS
            && same_canvas_body_point(last, point)
    }) {
        if super::can_present_selected(state) {
            super::request_presentation(state);
            return true;
        }
        return request_inline(state, false);
    }
    browser_ui_mut(state).inline_body_tap = Some((point, now, target));
    false
}

pub fn canvas_body_click_deadline(state: &EditorState) -> Option<u64> {
    let ui = browser_ui(state);
    if ui.inline_body_press.is_some() {
        return None;
    }
    ui.inline_body_tap
        .as_ref()
        .map(|(_, at, _)| at.saturating_add(BODY_DOUBLE_PRESS_MS))
}

/// A native guest with a pre-dispatch input monitor can enter Browse on the
/// first release and intercept the rest of this gesture before the page.
pub fn hand_off_canvas_body_click(state: &mut EditorState) -> Option<(Point2D, u64)> {
    let deadline = canvas_body_click_deadline(state)?;
    let (point, _, target) = browser_ui_mut(state).inline_body_tap.take()?;
    if state.tool == Tool::Select && inline_target(state).as_ref() == Some(&target) {
        request_inline(state, false);
        return Some((point, deadline));
    }
    None
}

/// An opaque iframe cannot intercept presses inside a cross-origin page.
/// Keep the editor as its input owner until it can rule out a second press.
pub fn settle_canvas_body_click(state: &mut EditorState, now: u64) {
    if canvas_body_click_deadline(state).is_some_and(|at| now >= at) {
        hand_off_canvas_body_click(state);
    }
}

pub fn set_canvas_pointer(state: &mut EditorState, point: Point2D) -> bool {
    let inserting = state.tool == Tool::Browser;
    let ui = browser_ui_mut(state);
    if ui
        .inline_body_press
        .as_ref()
        .is_some_and(|(down, _, _)| !same_canvas_body_point(*down, point))
    {
        ui.inline_body_press = None;
        ui.inline_body_tap = None;
    }
    let left_first_click = ui.inline_body_press.is_none()
        && ui
            .inline_body_tap
            .as_ref()
            .is_some_and(|(at, _, _)| !same_canvas_body_point(*at, point));
    let next = (inserting && point.is_finite()).then_some(point);
    let changed = std::mem::replace(&mut ui.canvas_pointer, next) != next;
    (left_first_click && hand_off_canvas_body_click(state).is_some()) || changed
}

pub fn canvas_pointer(state: &EditorState) -> Option<Point2D> {
    browser_ui(state).canvas_pointer
}
