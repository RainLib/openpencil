//! Native workspace account rows expose the same targets as pointer input.

use super::{AccountMenu, Row};
use crate::{widgets::Widget, Rect};
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{EditorState, TopBarButton};

const MENU_ID: u64 = 1_045;
const FIRST_ROW_ID: u64 = MENU_ID + 1;

pub fn row_id(row: Row) -> u64 {
    FIRST_ROW_ID + row as u64
}

pub fn row_for_id(id: u64) -> Option<Row> {
    Row::ALL
        .get(id.checked_sub(FIRST_ROW_ID)? as usize)
        .copied()
}

pub fn open_workspace_menu(state: &EditorState) -> Option<AccountMenu<'_>> {
    use super::super::{editor_navigation, top_bar_commands};
    let ui = &state.editor_ui;
    (top_bar_commands::desktop_style(ui)
        && AccountMenu::is_open(ui)
        && editor_navigation::available(state)
        && ui.editor_navigation.view.is_none()
        && !ui.home.dashboard.interactive()
        && !ui.scene_template_center.open
        && !ui.file_menu_open
        && !ui.import_menu_open
        && !ui.locale_picker.open
        && !ui.export_quick_menu_open
        && !ui.collab.panel.open)
        .then(|| AccountMenu::for_editor(state))
        .flatten()
}

pub(crate) fn extend(tree: &mut TreeUpdate, state: &EditorState, viewport_w: f32) {
    let Some(menu) = open_workspace_menu(state) else {
        return;
    };
    let trigger_id = crate::workspace_accessibility::desktop_command_id(TopBarButton::OpenAccount);
    let Some((_, trigger)) = tree
        .nodes
        .iter_mut()
        .find(|(id, _)| Some(id.0) == trigger_id)
    else {
        return;
    };
    trigger.set_controls(vec![NodeId(MENU_ID)]);
    let Some(window) = tree.tree.as_ref().map(|tree| tree.root) else {
        return;
    };
    let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| *id == window) else {
        return;
    };
    let mut children = root.children().to_vec();
    children.push(NodeId(MENU_ID));
    root.set_children(children);

    let rect = super::super::touch_overlay_geometry::account_menu_rect(state, &menu, viewport_w);
    let mut node = menu.access_node();
    node.set_bounds(bounds(rect));
    let mut rows = Vec::new();
    for (row, rect) in menu.placed_rows(rect) {
        let id = NodeId(row_id(row));
        let mut item = Node::new(Role::MenuItem);
        item.set_label(menu.label(row));
        item.set_bounds(bounds(rect));
        item.add_action(Action::Click);
        item.add_action(Action::Focus);
        if row == Row::Settings {
            item.set_keyboard_shortcut(if cfg!(target_os = "macos") {
                "Meta+,"
            } else {
                "Control+,"
            });
        }
        if row == Row::Fullscreen && cfg!(target_os = "macos") {
            item.set_keyboard_shortcut("Control+Meta+F");
        }
        rows.push(id);
        tree.nodes.push((id, item));
        if state.editor_ui.account_menu_focus == Some(row) {
            tree.focus = id;
        }
    }
    node.set_children(rows);
    tree.nodes.push((NodeId(MENU_ID), node));
}

fn bounds(rect: Rect) -> accesskit::Rect {
    accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    )
}
