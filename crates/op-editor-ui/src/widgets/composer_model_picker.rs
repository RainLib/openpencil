//! The professional editor's compact trigger for the shared chat model picker.

use accesskit::{Action, HasPopup, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::pickers::ComposerModelFocus as Focus;
use op_editor_core::{host_ui_transitions, EditorState};

use super::{hit_in_layout, walk_rows, PickerLayout, Row, SelectHit};
use crate::widgets::ai_chat_mention_picker;
use crate::widgets::chat_click_flow::apply_chat_hit;
use crate::widgets::editor_navigation_host::NavigationHost;
use crate::widgets::{AIChatHit, AIChatPlaceholder, PaintCx, Widget, TOP_BAR_HEIGHT};
use crate::{Point2D, Rect};

#[path = "composer_model_groups.rs"]
mod groups;
#[path = "composer_model_reasoning.rs"]
pub(super) mod reasoning;
use groups::{svg, Bands};

const WIDTH: f32 = 240.0;
const GAP: f32 = 4.0;
const NAMESPACE: u64 = 0x000C_0000_0000_0000;
pub const TRIGGER: u64 = NAMESPACE;
pub const DIALOG: u64 = NAMESPACE + 1;
pub const SEARCH: u64 = NAMESPACE + 2;
const LIST: u64 = NAMESPACE + 3;
const EMPTY: u64 = NAMESPACE + 4;
const CONNECT: u64 = NAMESPACE + 5;
const IMAGE: u64 = NAMESPACE + 6;
const SVG: u64 = NAMESPACE + 7;
const IMAGE_MENU: u64 = NAMESPACE + 8;
const IMAGE_EMPTY: u64 = NAMESPACE + 9;
const OPTION: u64 = NAMESPACE + 16;
const IMAGE_CHOICE: u64 = NAMESPACE + (1 << 32);

pub fn owns_id(id: u64) -> bool {
    id >> 48 == NAMESPACE >> 48
}

pub fn sequential_focus(id: u64) -> bool {
    matches!(id, TRIGGER | SEARCH | IMAGE | SVG | CONNECT)
}

pub(crate) fn popup_rect(dock: Rect, panel: &AIChatPlaceholder<'_>) -> Rect {
    let height = groups::height(
        &panel.state.available_models,
        panel.model_picker_input.text(),
    );
    let Some(trigger) = panel.composer_model_trigger(dock) else {
        return Rect::ZERO;
    };
    let width = dock.size.x.min(WIDTH);
    let right = trigger.origin.x + trigger.size.x;
    let bottom = trigger.origin.y - GAP;
    // Keep the chooser inside the window, including on short windows and
    // when the platform keyboard constrains the available height.
    let h = height.min((bottom - TOP_BAR_HEIGHT - 4.0).max(0.0));
    Rect::xywh((right - width).max(dock.origin.x), bottom - h, width, h)
}

/// The professional editor's composer owns this focus domain, not Studio Home.
pub fn owns_keyboard(state: &EditorState) -> bool {
    state.editor_ui.chat_model_picker.open && state.editor_ui.composer_model_focus.is_some()
}

pub fn search_focused(state: &EditorState) -> bool {
    owns_keyboard(state)
        && matches!(
            state.editor_ui.composer_model_focus,
            Some(Focus::Search | Focus::ImagePreview | Focus::SvgPreview)
        )
}

pub fn ime_anchor(state: &EditorState, dock: Rect) -> Option<Rect> {
    if !search_focused(state) {
        return None;
    }
    let layout =
        Bands::new(AIChatPlaceholder::from_editor(state).model_picker_bounds(dock)?).picker;
    Some(Rect::xywh(
        layout.search_text_x(),
        layout.search.origin.y + 7.0,
        1.0,
        18.0,
    ))
}

pub(crate) fn focus_search(state: &mut EditorState, now: u64) {
    state.editor_ui.composer_model_focus = Some(Focus::Search);
    state.editor_ui.chat_model_picker_input.touch(now);
}

pub(crate) fn toggle_reasoning(state: &mut EditorState, index: usize, now: u64) -> bool {
    reasoning::toggle(state, index, now)
}

pub(crate) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, picker: Rect) {
    if !panel.uses_composer_picker() {
        super::paint_model_picker(
            cx,
            &panel.theme,
            picker,
            &panel.state.available_models,
            panel.state.selected_model,
            panel.model_picker,
            panel.model_picker_input,
            panel.now_ms,
            panel.locale,
        );
        return;
    }
    let bands = Bands::new(picker);
    super::paint::paint_model_picker_with_layout(
        cx,
        &panel.theme,
        bands.picker,
        &panel.state.available_models,
        panel.state.selected_model,
        panel.model_picker,
        panel.model_picker_input,
        panel.now_ms,
        panel.locale,
        matches!(
            panel.composer_model_focus,
            Some(Focus::Search | Focus::ImagePreview | Focus::SvgPreview)
        ) || panel.composer_model_focus == Some(Focus::Connect)
            && bands.picker.footer.size.y <= 0.0
            || matches!(
                panel.composer_model_focus,
                Some(Focus::Image | Focus::ImageMenu { .. })
            ) && bands.image.is_none()
            || svg::active(panel.composer_model_focus) && bands.svg.is_none(),
    );
    groups::paint(panel, cx, bands);
}

/// The child uses the host's viewport to flip sides without changing the
/// chevron anchor or inventing a wider hit box across the gap.
impl AIChatPlaceholder<'_> {
    pub fn paint_with_model_child(
        &self,
        cx: &mut PaintCx<'_>,
        dock: Rect,
        width: f32,
        height: f32,
    ) {
        if self.editor_column && self.pinned_header.expanded {
            let surface = if self.theme.background.r < 0.5 {
                crate::Color::rgb_u8(24, 24, 27)
            } else {
                self.theme.background
            };
            let top = crate::widgets::TOP_BAR_HEIGHT;
            cx.backend.fill_rect(
                Rect::xywh(0.0, top, width, (height - top).max(0.0)),
                surface,
            );
        }
        self.paint(cx, dock);
        ai_chat_mention_picker::paint(self, cx, dock, height);
        if self.uses_composer_picker() {
            if let Some(card) = self.model_picker_bounds(dock) {
                let bands = Bands::new(card);
                groups::paint_child(self, cx, bands, width);
                svg::paint_child(self, cx, bands, width);
                reasoning::paint(self, cx, bands.picker, width);
            }
        }
    }
}

pub(crate) fn child_open(state: &EditorState) -> bool {
    owns_keyboard(state)
        && matches!(
            state.editor_ui.composer_model_focus,
            Some(
                Focus::ImageMenu { .. }
                    | Focus::ImagePreview
                    | Focus::SvgMenu
                    | Focus::SvgPreview
                    | Focus::Reasoning { .. }
            )
        )
}

pub(crate) fn child_contains(state: &EditorState, dock: Rect, width: f32, point: Point2D) -> bool {
    if !child_open(state) {
        return false;
    }
    let panel = AIChatPlaceholder::from_editor(state);
    panel.uses_composer_picker()
        && panel
            .model_picker_bounds(dock)
            .and_then(|card| {
                let bands = Bands::new(card);
                reasoning::bounds(&panel, bands.picker, width)
                    .or_else(|| svg::popup_bounds(&panel, bands, width))
                    .or_else(|| groups::popup_bounds(&panel, bands, width))
            })
            .is_some_and(|r| r.contains(point))
}

pub(crate) fn hit(panel: &AIChatPlaceholder<'_>, card: Rect, point: Point2D) -> Option<AIChatHit> {
    let bands = Bands::new(card);
    if let Some(hit) = bands.hit(point, panel.quiver_available) {
        return Some(hit);
    }
    let query = panel.model_picker_input.text();
    if bands.picker.clear_hit(point, query) {
        return Some(AIChatHit::ClearModelSearch);
    }
    if let Some(idx) = reasoning::hit(panel, bands.picker, point) {
        return Some(AIChatHit::ShowModelReasoning(idx));
    }
    match hit_in_layout(
        panel.model_picker,
        bands.picker,
        point,
        &panel.state.available_models,
        query,
    ) {
        SelectHit::Row(i) => Some(AIChatHit::SelectModel(i)),
        SelectHit::Inside => Some(AIChatHit::FocusModelSearch),
        SelectHit::Outside => None,
    }
}

pub(crate) fn toggle_image_menu(state: &mut EditorState) {
    groups::toggle(state);
}

pub(crate) fn toggle_svg_menu(state: &mut EditorState) {
    svg::toggle(state);
}

pub(crate) fn hover(state: &mut EditorState, dock: Rect, width: f32, point: Point2D) -> bool {
    if !search_focused(state) || state.editor_ui.touch_chrome() {
        return false;
    }
    let panel = AIChatPlaceholder::from_editor(state);
    if !panel.uses_composer_picker() {
        return false;
    }
    let Some(card) = panel.model_picker_bounds(dock) else {
        return false;
    };
    let bands = Bands::new(card);
    let svg_changed = svg::hover(state, bands, width, point);
    let image_changed = state.editor_ui.composer_model_focus != Some(Focus::SvgPreview)
        && groups::hover(state, bands, width, point);
    svg_changed || image_changed
}

pub fn catalog_hover(state: &EditorState, card: Rect, point: Point2D) -> Option<usize> {
    let picker = if owns_keyboard(state) {
        Bands::new(card).picker
    } else {
        PickerLayout::standard(card)
    };
    match hit_in_layout(
        &state.editor_ui.chat_model_picker,
        picker,
        point,
        &state.chat.available_models,
        state.editor_ui.chat_model_picker_input.text(),
    ) {
        SelectHit::Row(index) => Some(index),
        SelectHit::Inside | SelectHit::Outside => None,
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

pub(crate) fn press_child_or_dismiss(
    state: &mut EditorState,
    dock: Rect,
    width: f32,
    point: Point2D,
    now: u64,
) -> bool {
    if !owns_keyboard(state) {
        return false;
    }
    let panel = AIChatPlaceholder::from_editor(state);
    if !panel.uses_composer_picker() {
        return false;
    }
    let Some(card) = panel.model_picker_bounds(dock) else {
        return false;
    };
    let bands = Bands::new(card);
    if reasoning::press(state, bands.picker, width, point, now)
        || svg::press(state, bands, width, point, now)
        || groups::press(state, bands, width, point, now)
    {
        return true;
    }
    if dock.contains(point) || card.contains(point) {
        return false;
    }
    apply_chat_hit(state, AIChatHit::ToggleModelPicker, now);
    true
}

pub(crate) fn scroll(
    state: &mut EditorState,
    dock: Rect,
    width: f32,
    point: Point2D,
    delta: f32,
) -> Option<bool> {
    if !owns_keyboard(state) {
        return None;
    }
    let panel = AIChatPlaceholder::from_editor(state);
    if !panel.uses_composer_picker() {
        return None;
    }
    let bands = Bands::new(panel.model_picker_bounds(dock)?);
    if reasoning::bounds(&panel, bands.picker, width)
        .or_else(|| svg::popup_bounds(&panel, bands, width))
        .is_some_and(|r| r.contains(point))
    {
        return Some(false);
    }
    if let Some(changed) = groups::scroll(state, bands, width, point, delta) {
        return Some(changed);
    }
    let layout = bands.picker;
    if !layout.card.contains(point) {
        return None;
    }
    if !layout.list.contains(point) {
        return Some(false);
    }
    let ui = &mut state.editor_ui;
    let max = layout.scroll_max(
        &state.chat.available_models,
        ui.chat_model_picker_input.text(),
    );
    let next = (ui.chat_model_picker.scroll.offset.clamp(0.0, max) - delta).clamp(0.0, max);
    let changed = next != ui.chat_model_picker.scroll.offset;
    ui.chat_model_picker.scroll.offset = next;
    if changed {
        ui.chat_model_picker.hover = None;
        if matches!(ui.composer_model_focus, Some(Focus::Reasoning { .. })) {
            ui.composer_model_focus = Some(Focus::Search);
        }
    }
    Some(changed)
}

// Use the painted group order and scroll band, not flat catalog order.
fn rows(state: &EditorState, list: Rect) -> Vec<(usize, f32, f32)> {
    let mut rows = Vec::new();
    walk_rows(
        &state.chat.available_models,
        state.editor_ui.chat_model_picker_input.text(),
        list.origin.y,
        super::COMPOSER_ROWS,
        |row, y, h| {
            if let Row::Model { idx, .. } = row {
                rows.push((*idx, y, h));
            }
        },
    );
    rows
}

fn reveal(state: &mut EditorState, layout: PickerLayout, (index, y, h): (usize, f32, f32)) {
    let list = layout.list;
    let picker = &mut state.editor_ui.chat_model_picker;
    let top = y - list.origin.y;
    let max = layout.scroll_max(
        &state.chat.available_models,
        state.editor_ui.chat_model_picker_input.text(),
    );
    let offset = picker.scroll.offset.min(top).max(top + h - list.size.y);
    picker.hover = Some(index);
    picker.scroll.offset = offset.clamp(0.0, max);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn key(
    state: &mut EditorState,
    dock: Rect,
    width: f32,
    key: &str,
    value: Option<&str>,
    (modified, shift, alt): (bool, bool, bool),
    dom_text: bool,
    now: u64,
) -> Option<bool> {
    let focus = state.editor_ui.composer_model_focus?;
    let panel = AIChatPlaceholder::from_editor(state);
    if !panel.uses_composer_picker() {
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
    let bands = Bands::new(panel.model_picker_bounds(dock)?);
    let layout = bands.picker;
    if matches!(focus, Focus::Reasoning { .. }) && !modified && !alt {
        reasoning::key(state, key, now);
        return Some(true);
    }
    if matches!(focus, Focus::ImageMenu { .. }) && !modified && !alt {
        groups::key(state, bands, width, key, shift, now);
        return Some(true);
    }
    if focus == Focus::SvgMenu && !modified && !alt {
        match key {
            "Escape" | "ArrowLeft" => state.editor_ui.composer_model_focus = Some(Focus::Svg),
            "Tab" if shift => state.editor_ui.composer_model_focus = Some(Focus::Image),
            "Tab" => state.editor_ui.composer_model_focus = Some(Focus::Connect),
            "Enter" | " " if !state.svg_generation.is_busy() && bands.svg.is_some() => {
                svg::generate(state, now)
            }
            _ => {}
        }
        return Some(true);
    }
    match key {
        "Escape" if !modified && matches!(focus, Focus::ImagePreview | Focus::SvgPreview) => {
            focus_search(state, now)
        }
        "Escape" if !modified => {
            state.editor_ui.close_chat_model_picker();
            state.chat.input.touch(now);
        }
        "Tab" if !modified && !alt => {
            let mut order = vec![Focus::Search];
            if bands.image.is_some() {
                order.push(Focus::Image);
            }
            if bands.svg.is_some() && state.quiver_svg_allowed() {
                order.push(Focus::Svg);
            }
            if layout.footer.size.y > 0.0 {
                order.push(Focus::Connect);
            }
            let old = order.iter().position(|f| *f == focus).unwrap_or(0);
            let next = order[(old + if shift { order.len() - 1 } else { 1 }) % order.len()];
            if next == Focus::Search {
                focus_search(state, now);
            } else {
                state.editor_ui.composer_model_focus = Some(next);
            }
        }
        "Enter" | " " | "ArrowRight" | "ArrowDown"
            if !modified && !alt && focus == Focus::Image =>
        {
            if bands.image.is_some() {
                groups::toggle(state);
            }
        }
        "Enter" | " " | "ArrowRight" | "ArrowDown" if !modified && !alt && focus == Focus::Svg => {
            if bands.svg.is_some() {
                svg::toggle(state);
            }
        }
        "Enter" | " "
            if !modified && !alt && focus == Focus::Connect && layout.footer.size.y > 0.0 =>
        {
            apply_chat_hit(state, AIChatHit::ConnectMoreModels, now);
        }
        "Enter" if !modified && !shift && !alt && search_focused(state) => {
            let hot = state.editor_ui.chat_model_picker.hover;
            if let Some(index) = hot.filter(|i| rows(state, layout.list).iter().any(|r| r.0 == *i))
            {
                apply_chat_hit(state, AIChatHit::SelectModel(index), now);
            }
        }
        "ArrowDown" | "ArrowUp" if !modified && !alt => {
            if matches!(focus, Focus::ImagePreview | Focus::SvgPreview) {
                focus_search(state, now);
            }
            let options = rows(state, layout.list);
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
                reveal(state, layout, options[next]);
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
        "ArrowRight" if !modified => {
            if shift
                || !state.editor_ui.chat_model_picker_input.text().is_empty()
                || !state
                    .editor_ui
                    .chat_model_picker
                    .hover
                    .is_some_and(|i| reasoning::toggle(state, i, now))
            {
                state
                    .editor_ui
                    .chat_model_picker_input
                    .move_right(shift, now);
            }
        }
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
    width: f32,
) {
    let Some(anchor) = panel
        .composer_model_trigger(dock)
        .filter(|_| panel.uses_composer_picker())
    else {
        return;
    };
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
    let mut trigger = node(Role::Button, tr("ai.chooseModel"), anchor);
    trigger.set_has_popup(HasPopup::Dialog);
    trigger.set_expanded(picker.is_some());
    trigger.add_action(Action::Click);
    trigger.add_action(Action::Focus);
    if let Some(model) = state.chat.selected_model_entry() {
        trigger.set_description(model.display_name.clone());
    } else {
        trigger.set_description(panel.label_no_models.as_str());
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
    let bands = Bands::new(card);
    let layout = bands.picker;
    let list_rect = layout.list;
    let mut list = node(Role::ListBox, tr("ai.models"), list_rect);
    let mut search = node(Role::EditableComboBox, tr("ai.searchModels"), layout.search);
    search.set_value(panel.model_picker_input.text());
    search.set_expanded(true);
    search.push_controlled(NodeId(LIST));
    search.add_action(Action::Focus);
    let mut items = Vec::new();
    let options = rows(state, list_rect);
    let scroll = panel.model_picker.scroll.offset.clamp(
        0.0,
        layout.scroll_max(
            &state.chat.available_models,
            panel.model_picker_input.text(),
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
    let focus = groups::extend(tree, &mut children, panel, bands, width);
    let focus = reasoning::extend(tree, &mut children, panel, layout, width).or(focus);
    let mut dialog = node(Role::Dialog, tr("ai.chooseModel"), card);
    dialog.set_modal();
    dialog.set_children(children);
    tree.nodes.push((NodeId(DIALOG), dialog));
    tree.focus = focus.unwrap_or(NodeId(SEARCH));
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
    if !panel.uses_composer_picker() || panel.composer_model_trigger(dock).is_none() {
        return Some(false);
    }
    let picker = panel.model_picker_bounds(dock).map(Bands::new);
    if let Some(applied) =
        picker.and_then(|bands| reasoning::action(state, bands.picker, id, is_focus, now))
    {
        if applied {
            host.navigation_invalidate();
        }
        return Some(applied);
    }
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
        IMAGE if picker.is_some_and(|bands| bands.image.is_some()) => {
            if is_focus {
                state.editor_ui.composer_model_focus = Some(Focus::Image);
                state.editor_ui.chat_model_picker.hover = None;
            } else {
                groups::toggle(state);
            }
        }
        SVG if picker.is_some_and(|bands| bands.svg.is_some()) && state.quiver_svg_allowed() => {
            if is_focus {
                state.editor_ui.composer_model_focus = Some(Focus::Svg);
                state.editor_ui.chat_model_picker.hover = None;
            } else {
                svg::toggle(state);
            }
        }
        svg::GENERATE => {
            if state.svg_generation.is_busy()
                || !picker.is_some_and(|bands| {
                    svg::popup_bounds(&AIChatPlaceholder::from_editor(state), bands, w).is_some()
                })
            {
                return Some(false);
            }
            if is_focus {
                state.editor_ui.composer_model_focus = Some(Focus::SvgMenu);
            } else {
                svg::generate(state, now);
            }
        }
        CONNECT if picker.is_some_and(|bands| bands.picker.footer.size.y > 0.0) => {
            if is_focus {
                state.editor_ui.composer_model_focus = Some(Focus::Connect);
            } else {
                apply_chat_hit(state, AIChatHit::ConnectMoreModels, now);
            }
        }
        id if id >= IMAGE_CHOICE => {
            let Some(bands) = picker else {
                return Some(false);
            };
            if !groups::option_action(state, bands, w, (id - IMAGE_CHOICE) as usize, is_focus, now)
            {
                return Some(false);
            }
        }
        id if id >= OPTION && !is_focus => {
            let Some(bands) = picker else {
                return Some(false);
            };
            let index = (id - OPTION) as usize;
            if !rows(state, bands.picker.list).iter().any(|r| r.0 == index) {
                return Some(false);
            }
            apply_chat_hit(state, AIChatHit::SelectModel(index), now);
        }
        _ => return Some(false),
    }
    host.navigation_invalidate();
    Some(true)
}
