use super::{
    browser_ui, browser_ui_mut, draft, interactive_canvas_available, selected_slot,
    selected_target, BrowserSource, BrowserTarget, EditorState, NodeId, Point2D, Tool,
};

#[derive(Debug, PartialEq, Eq)]
pub struct InlineActivation {
    pub source: BrowserSource,
    pub fit: bool,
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

/// Explicit expansion may fit the camera. A double-click browses in place.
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
    // Browser nodes wait for two stationary releases, excluding grip drags.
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

pub fn arm_canvas_body_press(state: &mut EditorState, id: &NodeId, point: Point2D) {
    if state.tool == Tool::Select
        && id == &state.selection.anchor
        && selected_slot(state).is_some_and(super::is_authored)
        && can_preview_inline(state)
        && browser_ui(state).inline_pending.is_none()
    {
        browser_ui_mut(state).inline_body_press = Some(point);
    }
}

pub fn release_canvas_body_press(state: &mut EditorState, now: u64) -> bool {
    let valid = state.tool == Tool::Select && can_preview_inline(state);
    let ui = browser_ui_mut(state);
    let tap = ui.inline_body_press.take().filter(|_| valid);
    let previous = std::mem::replace(&mut ui.inline_body_tap, tap.map(|point| (point, now)));
    matches!((tap, previous), (Some(point), Some((last, at)))
        if now.saturating_sub(at) < crate::host_drag_transitions::CANVAS_DOUBLE_CLICK_MS
            && (point - last).length_squared() <= 16.0)
        && request_inline(state, false)
}

pub fn set_canvas_pointer(state: &mut EditorState, point: Point2D) -> bool {
    let inserting = state.tool == Tool::Browser;
    let ui = browser_ui_mut(state);
    if ui
        .inline_body_press
        .is_some_and(|down| (down - point).length_squared() > 16.0)
    {
        ui.inline_body_press = None;
        ui.inline_body_tap = None;
    }
    let next = (inserting && point.is_finite()).then_some(point);
    std::mem::replace(&mut ui.canvas_pointer, next) != next
}

pub fn canvas_pointer(state: &EditorState) -> Option<Point2D> {
    browser_ui(state).canvas_pointer
}
