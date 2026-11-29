//! One event route for the native and CanvasKit asset panels.

use op_editor_core::editor_ui_state::{
    editor_chrome_motion::ChromeControl,
    left_assets::{ComponentPlacement, LeftAssetPress},
    slides_panel_state::SlidesReorderScope,
};

use super::*;
use crate::widgets::editor_navigation_host::NavigationHost;

fn reset_scope(state: &mut EditorState) {
    let scope = state.document_generation();
    state.editor_ui.left_assets.activate_scope(scope);
}

pub fn blur_pointer(state: &mut EditorState) -> bool {
    let ui = &mut state.editor_ui;
    ui.left_assets.blur()
        | ui.editor_chrome_motion
            .keyboard_focus
            .take_if(|focus| matches!(focus, ChromeControl::WorkspaceTab(tab) if tab.is_assets()))
            .is_some()
}

pub(super) fn is_control(id: u64) -> bool {
    id >> 48 == HIT_PREFIX >> 48 && id != LIST_ID
}

fn focus(state: &mut EditorState, target: u64, keyboard: bool, now: u64) {
    reset_scope(state);
    let ui = &mut state.editor_ui;
    ui.editor_chrome_motion.keyboard_focus = None;
    ui.left_assets.focus = Some(target);
    ui.left_assets.keyboard_focus = keyboard;
    if target == SEARCH_ID {
        ui.left_assets.search.move_end(false, now);
    }
}

pub fn host_press(
    host: &mut (impl NavigationHost + ?Sized),
    point: Point2D,
    w: f32,
    h: f32,
) -> bool {
    let (_, _, now) = host.navigation_metrics();
    let document_epoch = host.navigation_document_epoch();
    let state = host.navigation_state();
    if !available(state, now) || !owns_point(state, point, w, h) {
        return false;
    }
    let Some(panel) = Panel::resolve(state, w, h).filter(|panel| contains(panel.body, point))
    else {
        return false;
    };
    let target = panel.hit(point);
    let item = target.and_then(|id| visible_item(&panel, id));
    let link_picker = item.as_ref().is_some_and(Item::is_bound_picker_target);
    let link_picker = link_picker || panel.missing_library_at(point);
    let component = match item {
        Some(Item::Origin(origin)) if !browser_library(state) => Some(ComponentPlacement {
            origin,
            document_epoch,
            press_point: point,
            point,
            dragging: false,
        }),
        _ => None,
    };
    if !link_picker {
        host.navigation_blur();
    }
    let state = host.navigation_state();
    reset_scope(state);
    state.editor_ui.slides_panel.hover = None;
    state.editor_ui.slides_panel.pressed = None;
    if let Some(target) = target {
        if target == SEARCH_ID {
            focus(state, target, false, now);
        } else {
            if link_picker {
                focus(state, target, false, now);
            }
            state.editor_ui.left_assets.pressed = Some(LeftAssetPress {
                row: target,
                scope: SlidesReorderScope::current(state),
                component,
            });
        }
        state.editor_ui.left_assets.hover = Some(target);
    }
    host.navigation_invalidate();
    true
}

pub fn host_hover(
    host: &mut (impl NavigationHost + ?Sized),
    point: Point2D,
    w: f32,
    h: f32,
) -> (bool, bool) {
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let (owns, hit) = if available(state, now) && owns_point(state, point, w, h) {
        Panel::resolve(state, w, h)
            .filter(|panel| contains(panel.body, point))
            .map_or((false, None), |panel| (true, panel.hit(point)))
    } else {
        (false, None)
    };
    let previous = std::mem::replace(&mut state.editor_ui.left_assets.hover, hit);
    let cleared_tab = owns && state.editor_ui.slides_panel.hover.take().is_some();
    let changed = hit != previous || cleared_tab;
    if changed {
        host.navigation_invalidate();
    }
    (owns, changed)
}

pub fn host_release(host: &mut (impl NavigationHost + ?Sized), w: f32, h: f32) -> bool {
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let Some(press) = state.editor_ui.left_assets.pressed.take() else {
        return false;
    };
    if press.component.is_some() {
        if placement::finish_component_placement(host, press, (w, h)) {
            host.navigation_invalidate();
        }
        return true;
    }
    if state.editor_ui.left_assets.hover == Some(press.row)
        && press.scope == SlidesReorderScope::current(state)
        && available(state, now)
    {
        if let Some(item) =
            Panel::resolve(state, w, h).and_then(|panel| visible_item(&panel, press.row))
        {
            activate(host, item, w, h);
        }
    }
    host.navigation_invalidate();
    true
}

pub fn scroll(
    state: &mut EditorState,
    point: Point2D,
    delta: f32,
    w: f32,
    h: f32,
    now: u64,
) -> Option<bool> {
    // The armed pointer owns its source until release, including wheel/trackpad input
    // routed through this panel. Do not scroll the row out from under it.
    if state.editor_ui.left_assets.component_placement_captured() {
        return Some(false);
    }
    if !available(state, now) {
        return None;
    }
    let panel = Panel::resolve(state, w, h)?;
    if !contains(panel.list, point) {
        return owns_point(state, point, w, h).then_some(false);
    }
    reset_scope(state);
    let scroll = panel_scroll(state);
    scroll.offset = panel.offset;
    let changed = crate::util::scroll_by_max(scroll, -delta, panel.max_scroll);
    if changed {
        state.editor_ui.left_assets.hover = None;
        state.editor_ui.left_assets.pressed = None;
    }
    Some(changed)
}

fn panel_scroll(state: &mut EditorState) -> &mut jian_core::scroll::ScrollState {
    let ui = &mut state.editor_ui;
    if ui.slides_panel.tab == LeftPanelTab::Components {
        &mut ui.left_assets.component_scroll
    } else {
        &mut ui.left_assets.library_scroll
    }
}

fn visible_item(panel: &Panel, id: u64) -> Option<Item> {
    panel.visible_rows().find_map(|(row, rect)| {
        (row.item.id() == Some(id) && panel.clip_to_list(row.target_rect(rect)?).is_some())
            .then(|| row.item.clone())
    })
}

fn activate(host: &mut (impl NavigationHost + ?Sized), item: Item, w: f32, h: f32) {
    if let Item::Origin(component) = item {
        let (_, _, now) = host.navigation_metrics();
        if browser_library(host.navigation_state()) {
            host.navigation_state()
                .notify_document_rejection(op_editor_core::CollabGateReason::ReadOnly, now);
            return;
        }
        placement::tap(host, &component, w, h);
        return;
    }
    if let Item::Create(enabled) = item {
        if enabled {
            host.navigation_property_action(super::super::PropertyPanelAction::CreateComponent);
        }
        return;
    }
    let epoch = host.navigation_document_epoch();
    let now = host.navigation_metrics().2;
    if let Item::MissingLibrary {
        target: Some(target),
        ..
    } = item
    {
        let state = host.navigation_state();
        if target.scope.document_epoch == epoch && linked_picker_surface_available(state, now) {
            state.editor_ui.left_assets.open_locate_library(target);
        }
        return;
    }
    let ui = &mut host.navigation_state().editor_ui;
    match item {
        Item::LinkedHeading(scope) if scope.document_epoch == epoch => {
            ui.left_assets.request_link_pick(scope)
        }
        Item::Browse | Item::Kit(_) => {
            ui.component_browser_kit_id = if let Item::Kit(id) = item {
                Some(id)
            } else {
                None
            };
            ui.component_browser_category = None;
            ui.component_browser_search.clear();
            ui.component_browser_select_all = false;
            ui.component_browser_hover = None;
            ui.component_browser_kit_picker_open = false;
            ui.component_browser_confirm_delete_kit = None;
            ui.component_browser_open = true;
            ui.left_assets.blur();
        }
        Item::Import => {
            ui.component_browser_kit_request = Some(op_editor_core::KitIoRequest::Import)
        }
        _ => {}
    }
}

pub(super) fn browser_library(state: &EditorState) -> bool {
    use op_editor_core::editor_ui_state::chrome::BrowserLibraryMenu;
    state.editor_ui.browser_library_menu == BrowserLibraryMenu::DownloadCopy
}

pub fn host_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus_only: bool,
) -> Option<bool> {
    let (w, h, now) = host.navigation_metrics();
    let epoch = host.navigation_document_epoch();
    if !is_control(id) {
        if focus_only && host.navigation_state().editor_ui.left_assets.blur() {
            host.navigation_invalidate();
        }
        return None;
    }
    let state = host.navigation_state();
    if !available(state, now) {
        return Some(false);
    }
    let Some(panel) = Panel::resolve(state, w, h) else {
        return Some(false);
    };
    let item = visible_item(&panel, id);
    if matches!(&item, Some(Item::MissingLibrary { target: Some(target), .. }) if target.scope.document_epoch != epoch)
    {
        return Some(false);
    }
    if item.is_none() && !(id == SEARCH_ID && panel.search.is_some()) {
        return Some(false);
    }
    if state.editor_ui.left_assets.focus != Some(id)
        || focus_only && !state.editor_ui.left_assets.keyboard_focus
        || state.ui.property_focus.is_some()
        || state.chat.focused
    {
        if !item.as_ref().is_some_and(Item::is_bound_picker_target) {
            host.navigation_blur();
        }
        focus(host.navigation_state(), id, true, now);
    }
    if !focus_only {
        if let Some(item) = item {
            activate(host, item, w, h);
        }
    }
    host.navigation_invalidate();
    Some(true)
}

fn reset_filter(state: &mut EditorState) {
    let ui = &mut state.editor_ui.left_assets;
    ui.component_scroll.offset = 0.0;
    ui.hover = None;
    ui.pressed = None;
}

pub fn text(state: &mut EditorState, text: &str, now: u64) -> bool {
    if !search_focused(state) {
        return false;
    }
    let clean: String = text.chars().filter(|c| !c.is_control()).take(128).collect();
    let input = &mut state.editor_ui.left_assets.search;
    if !clean.is_empty() && (input.text().len() <= 512 || input.is_select_all()) {
        input.insert_str(&clean, now);
        reset_filter(state);
    }
    true
}

/// Browser and desktop use the same text and row keys. Tab enters the body
/// from its tab and reveals rows as it traverses; it can leave at the end.
pub fn host_key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    value: Option<&str>,
    (modified, shift, alt): (bool, bool, bool),
    dom_text: bool,
) -> Option<bool> {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    use crate::workspace_accessibility::{COMPONENTS_TAB_ID, LIBRARIES_TAB_ID};
    if !modified
        && !alt
        && !state.editor_ui.component_browser_open
        && !super::super::editor_menus::higher_surface(state, now)
        && matches!(key, "Enter" | " ")
    {
        let id = match state.editor_ui.editor_chrome_motion.keyboard_focus {
            Some(ChromeControl::WorkspaceTab(LeftPanelTab::Components)) => Some(COMPONENTS_TAB_ID),
            Some(ChromeControl::WorkspaceTab(LeftPanelTab::Libraries)) => Some(LIBRARIES_TAB_ID),
            _ => None,
        };
        if let Some(id) = id {
            return Some(host.workspace_control_action(id, false));
        }
    }
    if !available(state, now) {
        return None;
    }
    let current = state
        .editor_ui
        .left_assets
        .focus
        .filter(|_| state.editor_ui.left_assets.scope == Some(state.document_generation()));
    let tab = state.editor_ui.slides_panel.tab;
    let from_tab = state.editor_ui.editor_chrome_motion.keyboard_focus
        == Some(ChromeControl::WorkspaceTab(tab));
    if current.is_none() && !(key == "Tab" && from_tab && !shift && !modified && !alt) {
        return None;
    }
    let search = current == Some(SEARCH_ID);
    if search {
        let changed_query = matches!(key, "Backspace" | "Delete") && !modified;
        let input = &mut state.editor_ui.left_assets.search;
        match key {
            "Backspace" if !modified => input.backspace(now),
            "Delete" if !modified => input.delete_forward(now),
            "ArrowLeft" if !modified => input.move_left(shift, now),
            "ArrowRight" if !modified => input.move_right(shift, now),
            "Home" => input.move_home(shift, now),
            "End" => input.move_end(shift, now),
            "a" | "A" if modified => input.select_all(),
            "v" | "V" if modified => return Some(false),
            "Tab" | "ArrowUp" | "ArrowDown" | "Escape" if !modified => {
                return move_focus(host, current, key, shift);
            }
            _ if !modified && !alt && value.is_some() && key != "Enter" => {
                if dom_text {
                    return Some(false);
                }
                text(state, value.unwrap_or_default(), now);
            }
            _ => return Some(true),
        }
        if changed_query {
            reset_filter(state);
        }
        host.navigation_invalidate();
        return Some(true);
    }
    if modified || alt {
        return None;
    }
    if matches!(key, "Delete" | "Backspace") {
        return Some(true);
    }
    if matches!(key, "Enter" | " ") {
        let item = Panel::resolve(state, w, h).and_then(|panel| visible_item(&panel, current?));
        if let Some(item) = item {
            activate(host, item, w, h);
        }
        host.navigation_invalidate();
        return Some(true);
    }
    move_focus(host, current, key, shift)
}

fn move_focus(
    host: &mut (impl NavigationHost + ?Sized),
    current: Option<u64>,
    key: &str,
    shift: bool,
) -> Option<bool> {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let panel = Panel::resolve(state, w, h)?;
    let mut targets: Vec<_> = panel.search.into_iter().map(|_| SEARCH_ID).collect();
    targets.extend(panel.rows.iter().filter_map(|row| {
        if matches!(row.item, Item::Create(false)) {
            return None;
        }
        row.target_rect(Rect::xywh(0.0, 0.0, panel.list.size.x, row.height))?;
        row.item.id()
    }));
    let index = current.and_then(|current| targets.iter().position(|id| *id == current));
    let next = match key {
        "Tab" if shift => index.and_then(|i| i.checked_sub(1)),
        "Tab" => Some(index.map_or(0, |i| i + 1)),
        "ArrowDown" => Some(index.map_or(0, |i| (i + 1).min(targets.len().saturating_sub(1)))),
        "ArrowUp" => Some(index.unwrap_or(0).saturating_sub(1)),
        "Home" => Some(0),
        "End" => targets.len().checked_sub(1),
        "Escape" => None,
        _ => return None,
    };
    if let Some(target) = next.and_then(|index| targets.get(index)).copied() {
        if target != SEARCH_ID && panel.list.size.y <= 0.0 {
            return None;
        }
        focus(state, target, true, now);
        if let Some(row) = panel.rows.iter().find(|row| row.item.id() == Some(target)) {
            let offset = if row.offset < panel.offset {
                row.offset
            } else {
                panel
                    .offset
                    .max(row.offset + row.height - panel.list.size.y)
            };
            panel_scroll(state).offset = offset.clamp(0.0, panel.max_scroll);
        }
    } else if key == "Escape" || shift && key == "Tab" {
        state.editor_ui.left_assets.blur();
        state.editor_ui.editor_chrome_motion.keyboard_focus = Some(ChromeControl::WorkspaceTab(
            state.editor_ui.slides_panel.tab,
        ));
    } else {
        state.editor_ui.left_assets.blur();
        host.navigation_invalidate();
        return None;
    }
    host.navigation_invalidate();
    Some(true)
}
