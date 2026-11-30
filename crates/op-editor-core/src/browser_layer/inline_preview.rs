use super::{
    browser_ui, browser_ui_mut, draft, interactive_canvas_available, selected_slot,
    selected_target, BrowserSource, BrowserTarget, EditorState, NodeId,
};

pub fn set_inline_capability(state: &mut EditorState, available: bool) {
    let ui = browser_ui_mut(state);
    ui.inline_available = available;
    if !available {
        ui.inline_pending = None;
    }
}

pub fn inline_capable(state: &EditorState) -> bool {
    browser_ui(state).inline_available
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

/// Activate only the explicit selection. A single press remains an ordinary
/// selection/drag gesture and a transient preview never enters undo history.
pub fn request_inline_preview(state: &mut EditorState) -> bool {
    let target = inline_target(state);
    let requested = target.is_some();
    browser_ui_mut(state).inline_pending = target;
    if requested {
        state.editor_ui.last_canvas_click = None;
    }
    requested
}

pub fn request_inline_for_canvas_hit(state: &mut EditorState, hit: &NodeId) -> bool {
    hit == &state.selection.anchor && request_inline_preview(state)
}

pub fn take_inline_preview_request(state: &mut EditorState) -> Option<BrowserSource> {
    let request = browser_ui_mut(state).inline_pending.take()?;
    if state.editor_ui.editor_navigation.view.is_some() {
        return None;
    }
    inline_target(state)?;
    request.resolve(state)
}
