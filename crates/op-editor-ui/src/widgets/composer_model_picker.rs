//! The professional editor's compact trigger for the shared chat model picker.

use accesskit::{Action, HasPopup, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::pickers::ComposerModelFocus as Focus;
use op_editor_core::{host_ui_transitions, EditorState};

use super::{footer_rect, model_list_rect, search_field_rect, walk_rows, Row};
use crate::widgets::chat_click_flow::apply_chat_hit;
use crate::widgets::editor_composer_card::model_trigger;
use crate::widgets::editor_navigation_host::NavigationHost;
use crate::widgets::{AIChatHit, AIChatPlaceholder, PaintCx, TOP_BAR_HEIGHT};
use crate::{Point2D, Rect};

const WIDTH: f32 = 240.0;
const GAP: f32 = 4.0;
const NAMESPACE: u64 = 0x000C_0000_0000_0000;
pub const TRIGGER: u64 = NAMESPACE;
pub const DIALOG: u64 = NAMESPACE + 1;
pub const SEARCH: u64 = NAMESPACE + 2;
const LIST: u64 = NAMESPACE + 3;
const EMPTY: u64 = NAMESPACE + 4;
const CONNECT: u64 = NAMESPACE + 5;
const OPTION: u64 = NAMESPACE + 16;

pub fn owns_id(id: u64) -> bool {
    id >> 48 == NAMESPACE >> 48
}

pub fn sequential_focus(id: u64) -> bool {
    matches!(id, TRIGGER | SEARCH | CONNECT)
}

pub(crate) fn popup_rect(dock: Rect, height: f32) -> Rect {
    let trigger = model_trigger(dock);
    let width = dock.size.x.min(WIDTH);
    let right = trigger.origin.x + trigger.size.x;
    let bottom = trigger.origin.y - GAP;
    let h = height.min((bottom - TOP_BAR_HEIGHT).max(0.0));
    Rect::xywh((right - width).max(dock.origin.x), bottom - h, width, h)
}

/// Only the compact editor entry has this focus domain. Home and the Agent
/// sidebar keep their existing picker and don't acquire the composer caret.
pub fn owns_keyboard(state: &EditorState) -> bool {
    state.editor_ui.chat_model_picker.open && state.editor_ui.composer_model_focus.is_some()
}

pub fn search_focused(state: &EditorState) -> bool {
    owns_keyboard(state) && state.editor_ui.composer_model_focus == Some(Focus::Search)
}

pub fn ime_anchor(state: &EditorState, dock: Rect) -> Option<Rect> {
    if !search_focused(state) {
        return None;
    }
    let field = search_field_rect(AIChatPlaceholder::from_editor(state).model_picker_bounds(dock)?);
    Some(Rect::xywh(
        field.origin.x + 32.0,
        field.origin.y + 7.0,
        1.0,
        18.0,
    ))
}

pub(crate) fn focus_search(state: &mut EditorState, now: u64) {
    state.editor_ui.composer_model_focus = Some(Focus::Search);
    state.editor_ui.chat_model_picker_input.touch(now);
}

pub(crate) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, picker: Rect) {
    let footer_focused = panel.composer_model_focus == Some(Focus::Connect);
    super::paint::paint_model_picker_with_focus(
        cx,
        &panel.theme,
        picker,
        &panel.state.available_models,
        panel.state.selected_model,
        panel.model_picker,
        panel.model_picker_input,
        panel.now_ms,
        panel.locale,
        !footer_focused,
    );
    if footer_focused {
        let footer = footer_rect(picker);
        if footer.size.y > 4.0 {
            cx.backend.stroke_round_rect(
                Rect::xywh(
                    footer.origin.x + 2.0,
                    footer.origin.y + 2.0,
                    footer.size.x - 4.0,
                    footer.size.y - 4.0,
                ),
                6.0,
                panel.theme.ring,
                1.0,
            );
        }
    }
}

pub(crate) fn text(state: &mut EditorState, value: &str, now: u64) -> bool {
    if !owns_keyboard(state) {
        return false;
    }
    if search_focused(state) {
        for ch in value.chars() {
            host_ui_transitions::chat_model_picker_text(&mut state.editor_ui, ch, now);
        }
    }
    true
}

pub(crate) fn dismiss_outside(
    state: &mut EditorState,
    dock: Rect,
    point: Point2D,
    now: u64,
) -> bool {
    if !owns_keyboard(state) || dock.contains(point) {
        return false;
    }
    if AIChatPlaceholder::from_editor(state)
        .model_picker_bounds(dock)
        .is_some_and(|card| card.contains(point))
    {
        return false;
    }
    apply_chat_hit(state, AIChatHit::ToggleModelPicker, now);
    true
}

// Use the painted group order and scroll band, not flat catalog order.
fn rows(state: &EditorState, list: Rect) -> Vec<(usize, f32, f32)> {
    let mut rows = Vec::new();
    walk_rows(
        &state.chat.available_models,
        state.editor_ui.chat_model_picker_input.text(),
        list.origin.y,
        |row, y, h| {
            if let Row::Model { idx, .. } = row {
                rows.push((*idx, y, h));
            }
        },
    );
    rows
}

fn reveal(state: &mut EditorState, card: Rect, (index, y, h): (usize, f32, f32)) {
    let list = model_list_rect(card);
    let picker = &mut state.editor_ui.chat_model_picker;
    let top = y - list.origin.y;
    let max = super::max_picker_scroll_in_rect(
        &state.chat.available_models,
        state.editor_ui.chat_model_picker_input.text(),
        card,
    );
    let offset = picker.scroll.offset.min(top).max(top + h - list.size.y);
    picker.hover = Some(index);
    picker.scroll.offset = offset.clamp(0.0, max);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn key(
    state: &mut EditorState,
    dock: Rect,
    key: &str,
    value: Option<&str>,
    (modified, shift, alt): (bool, bool, bool),
    dom_text: bool,
    now: u64,
) -> Option<bool> {
    state.editor_ui.composer_model_focus?;
    let panel = AIChatPlaceholder::from_editor(state);
    if !panel.floating_draft() {
        return None;
    }
    if !owns_keyboard(state) {
        if state.editor_ui.composer_model_focus == Some(Focus::Trigger) && !modified && !alt {
            if matches!(key, "Enter" | " ") {
                apply_chat_hit(state, AIChatHit::ToggleModelPicker, now);
                return Some(true);
            }
        }
        return None;
    }
    let card = panel.model_picker_bounds(dock)?;
    match key {
        "Escape" if !modified => {
            state.editor_ui.close_chat_model_picker();
            state.chat.input.touch(now);
        }
        "Tab" if !modified => {
            if search_focused(state) && footer_rect(card).size.y > 0.0 {
                state.editor_ui.composer_model_focus = Some(Focus::Connect);
            } else {
                focus_search(state, now);
            }
        }
        "Enter" | " " if !modified && !alt && !search_focused(state) => {
            apply_chat_hit(state, AIChatHit::ConnectMoreModels, now);
        }
        "Enter" if !modified && !shift && !alt => {
            let hot = state.editor_ui.chat_model_picker.hover;
            if let Some(index) =
                hot.filter(|i| rows(state, model_list_rect(card)).iter().any(|r| r.0 == *i))
            {
                apply_chat_hit(state, AIChatHit::SelectModel(index), now);
            }
        }
        "ArrowDown" | "ArrowUp" if !modified && !alt => {
            let options = rows(state, model_list_rect(card));
            if let Some(last) = options.len().checked_sub(1) {
                let current = options
                    .iter()
                    .position(|row| Some(row.0) == state.editor_ui.chat_model_picker.hover);
                let next = if key == "ArrowDown" {
                    current.map_or(0, |i| (i + 1).min(last))
                } else {
                    current.map_or(last, |i| i.saturating_sub(1))
                };
                focus_search(state, now);
                reveal(state, card, options[next]);
            }
        }
        _ if !search_focused(state) => {}
        "Backspace" if !modified => {
            host_ui_transitions::chat_model_picker_backspace(&mut state.editor_ui, now);
        }
        "Delete" if !modified => {
            let ui = &mut state.editor_ui;
            ui.chat_model_picker_input.delete_forward(now);
            ui.chat_model_picker.scroll.offset = 0.0;
            ui.chat_model_picker.hover = None;
        }
        "ArrowLeft" if !modified => state
            .editor_ui
            .chat_model_picker_input
            .move_left(shift, now),
        "ArrowRight" if !modified => state
            .editor_ui
            .chat_model_picker_input
            .move_right(shift, now),
        "Home" => state
            .editor_ui
            .chat_model_picker_input
            .move_home(shift, now),
        "End" => state.editor_ui.chat_model_picker_input.move_end(shift, now),
        "a" | "A" if modified => state.editor_ui.chat_model_picker_input.select_all(),
        "v" | "V" if modified => return Some(false),
        _ if !modified && value.is_some_and(|s| s.chars().any(|ch| !ch.is_control())) => {
            if dom_text {
                return Some(false);
            }
            text(state, value.unwrap_or_default(), now);
        }
        _ => {}
    }
    Some(true)
}

fn node(role: Role, label: impl Into<Box<str>>, rect: Rect) -> Node {
    let mut n = Node::new(role);
    n.set_label(label);
    n.set_bounds(accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    ));
    n
}

#[cfg(test)]
#[path = "composer_model_picker_tests.rs"]
mod tests;

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    panel: &AIChatPlaceholder<'_>,
    state: &EditorState,
    dock: Rect,
) {
    if !panel.floating_draft() {
        return;
    }
    let Some(root_id) = tree.tree.as_ref().map(|tree| tree.root) else {
        return;
    };
    let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| *id == root_id) else {
        return;
    };
    let mut children = root.children().to_vec();
    let after = super::super::ai_chat_run_settings::accessibility::TRIGGER_ID;
    let place = children
        .iter()
        .position(|id| id.0 == after)
        .map_or(children.len(), |i| i + 1);
    children.insert(place, NodeId(TRIGGER));
    let picker = panel.model_picker_bounds(dock);
    if picker.is_some() {
        children.push(NodeId(DIALOG));
    }
    root.set_children(children);
    let tr = |key| op_i18n::translate(panel.locale, key);
    let mut trigger = node(Role::Button, tr("ai.chooseModel"), model_trigger(dock));
    trigger.set_has_popup(HasPopup::Dialog);
    trigger.set_expanded(picker.is_some());
    trigger.add_action(Action::Click);
    trigger.add_action(Action::Focus);
    if let Some(model) = state.chat.selected_model_entry() {
        trigger.set_description(model.display_name.clone());
    }
    if picker.is_some() {
        trigger.push_controlled(NodeId(DIALOG));
    }
    tree.nodes.push((NodeId(TRIGGER), trigger));
    let Some(card) = picker else {
        if panel.composer_model_focus == Some(Focus::Trigger) {
            tree.focus = NodeId(TRIGGER);
        }
        return;
    };
    let list_rect = model_list_rect(card);
    let mut list = node(Role::ListBox, tr("ai.models"), list_rect);
    let mut search = node(
        Role::EditableComboBox,
        tr("ai.searchModels"),
        search_field_rect(card),
    );
    search.set_value(panel.model_picker_input.text());
    search.set_expanded(true);
    search.push_controlled(NodeId(LIST));
    search.add_action(Action::Focus);
    let mut items = Vec::new();
    let options = rows(state, list_rect);
    let scroll = panel.model_picker.scroll.offset.clamp(
        0.0,
        super::max_picker_scroll_in_rect(
            &state.chat.available_models,
            panel.model_picker_input.text(),
            card,
        ),
    );
    for (idx, y, h) in &options {
        let top = (y - scroll).max(list_rect.origin.y);
        let bottom = (y - scroll + h).min(list_rect.origin.y + list_rect.size.y);
        if bottom <= top {
            continue;
        }
        let entry = &state.chat.available_models[*idx];
        let id = NodeId(OPTION + *idx as u64);
        let mut option = node(
            Role::ListBoxOption,
            entry.display_name.as_str(),
            Rect::xywh(list_rect.origin.x, top, list_rect.size.x, bottom - top),
        );
        option.set_selected(*idx == state.chat.selected_model);
        option.set_description(super::group_label_for_entry(entry));
        option.add_action(Action::Click);
        if panel.model_picker.hover == Some(*idx) && search_focused(state) {
            search.set_active_descendant(id);
        }
        items.push(id);
        tree.nodes.push((id, option));
    }
    list.set_children(items);
    tree.nodes.push((NodeId(LIST), list));
    tree.nodes.push((NodeId(SEARCH), search));
    let mut children = vec![NodeId(SEARCH), NodeId(LIST)];
    if options.is_empty() {
        tree.nodes.push((
            NodeId(EMPTY),
            node(Role::Status, tr("ai.noModelsFound"), list_rect),
        ));
        children.push(NodeId(EMPTY));
    }
    let footer = footer_rect(card);
    if footer.size.y > 0.0 {
        let mut connect = node(Role::Button, tr("home.connectMoreModels"), footer);
        connect.add_action(Action::Click);
        connect.add_action(Action::Focus);
        children.push(NodeId(CONNECT));
        tree.nodes.push((NodeId(CONNECT), connect));
    }
    let mut dialog = node(Role::Dialog, tr("ai.chooseModel"), card);
    dialog.set_modal();
    dialog.set_children(children);
    tree.nodes.push((NodeId(DIALOG), dialog));
    tree.focus = NodeId(
        if panel.composer_model_focus == Some(Focus::Connect) && footer.size.y > 0.0 {
            CONNECT
        } else {
            SEARCH
        },
    );
}

pub(crate) fn host_action<H: NavigationHost>(
    host: &mut H,
    id: u64,
    is_focus: bool,
) -> Option<bool> {
    if !owns_id(id) {
        if is_focus
            && host.navigation_state().editor_ui.composer_model_focus == Some(Focus::Trigger)
        {
            host.navigation_state().editor_ui.composer_model_focus = None;
            host.navigation_invalidate();
        }
        return None;
    }
    let (w, h, now) = host.navigation_metrics();
    let Some(dock) = host.navigation_composer(w, h) else {
        return Some(false);
    };
    let state = host.navigation_state();
    let panel = AIChatPlaceholder::from_editor(state);
    if !panel.floating_draft() {
        return Some(false);
    }
    let picker = panel.model_picker_bounds(dock);
    match id {
        TRIGGER if !is_focus => {
            apply_chat_hit(state, AIChatHit::ToggleModelPicker, now);
        }
        TRIGGER if picker.is_none() => {
            state.editor_ui.composer_model_focus = Some(Focus::Trigger);
            state.editor_ui.run_settings.focus = None;
            state.chat.focused = false; // Retain the caret and its selection for return.
        }
        SEARCH if picker.is_some() => focus_search(state, now),
        CONNECT if picker.is_some_and(|card| footer_rect(card).size.y > 0.0) => {
            if is_focus {
                state.editor_ui.composer_model_focus = Some(Focus::Connect);
            } else {
                apply_chat_hit(state, AIChatHit::ConnectMoreModels, now);
            }
        }
        id if id >= OPTION && !is_focus => {
            let Some(card) = picker else {
                return Some(false);
            };
            let index = (id - OPTION) as usize;
            if !rows(state, model_list_rect(card))
                .iter()
                .any(|r| r.0 == index)
            {
                return Some(false);
            }
            apply_chat_hit(state, AIChatHit::SelectModel(index), now);
        }
        _ => return Some(false),
    }
    host.navigation_invalidate();
    Some(true)
}
