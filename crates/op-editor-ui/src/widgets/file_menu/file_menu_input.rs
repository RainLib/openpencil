use op_editor_core::{editor_ui_state::EditorUiState, EditorState};

use super::{FileMenu, FileMenuChoice};
use crate::{Point2D, Rect};

pub fn close(ui: &mut EditorUiState, restore_trigger: bool) {
    ui.file_menu_open = false;
    ui.product_menu.showing_resources = false;
    ui.file_menu.hover = None;
    ui.file_menu_scroll = 0.0;
    ui.file_menu_return_focus = restore_trigger;
}

pub(crate) enum FileMenuKey {
    Handled,
    Run(FileMenuChoice),
}

pub(crate) fn key(
    state: &mut EditorState,
    anchor: Rect,
    (w, h): (f32, f32),
    key: &str,
    (modified, _, alt): (bool, bool, bool),
) -> Option<FileMenuKey> {
    if !super::available(state) {
        return None;
    }
    let ui = &mut state.editor_ui;
    if !ui.file_menu_open || modified || alt {
        return None;
    }
    let current = ui.file_menu.hover;
    match key {
        "Escape" | "Tab" => close(ui, key == "Escape"),
        "ArrowDown" | "ArrowUp" | "Home" | "End" => {
            let menu = FileMenu::from_editor_ui(ui, 0);
            let panel = menu.rect_in(anchor, w, h);
            let actions = || {
                menu.items().filter_map(|item| match item {
                    super::Item::Action(row) => Some(row),
                    _ => None,
                })
            };
            let next = match key {
                "Home" => actions().next(),
                "End" => actions().last(),
                "ArrowDown" => actions()
                    .find(|&i| current.is_none_or(|row| i > row))
                    .or_else(|| actions().next()),
                _ => actions()
                    .filter(|&i| current.is_none_or(|row| i < row))
                    .last()
                    .or_else(|| actions().last()),
            }?;
            let scroll = menu.scroll_to_row(panel, next);
            ui.file_menu.hover = Some(next);
            ui.file_menu_scroll = scroll;
        }
        "Enter" | " " => {
            let menu = FileMenu::from_editor_ui(ui, 0);
            let choice = current.and_then(|row| menu.choice_for_row(row));
            if let Some(choice) = choice {
                return Some(FileMenuKey::Run(choice));
            }
        }
        // Prevent editor shortcuts from acting on the hidden selection.
        _ => {}
    }
    Some(FileMenuKey::Handled)
}

pub(crate) fn scroll(
    state: &mut EditorState,
    anchor: Rect,
    (w, h): (f32, f32),
    point: Point2D,
    delta: f32,
) -> Option<bool> {
    if !super::available(state) {
        return None;
    }
    let ui = &mut state.editor_ui;
    if !ui.file_menu_open {
        return None;
    }
    let menu = FileMenu::from_editor_ui(ui, 0);
    let panel = menu.rect_in(anchor, w, h);
    if !panel.contains(point) || !delta.is_finite() || delta == 0.0 {
        return Some(false);
    }
    let offset = (menu.offset(panel) - delta).clamp(0.0, menu.max_scroll(panel));
    if offset == ui.file_menu_scroll {
        return Some(false);
    }
    ui.file_menu_scroll = offset;
    ui.file_menu.hover = FileMenu::from_editor_ui(ui, 0).hovered_at(panel, point);
    Some(true)
}
