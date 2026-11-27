use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::EditorState;

use super::{FileMenu, FileMenuKey, Item};
use crate::{widgets::TopBar, Rect};

pub const FILE_MENU_TRIGGER_ID: u64 = 43_540;
pub const FILE_MENU_ID: u64 = 43_541;
const ROW_ID: u64 = 43_560;

pub fn is_file_menu_id(id: u64) -> bool {
    (FILE_MENU_TRIGGER_ID..44_000).contains(&id)
}

pub(crate) fn available(state: &EditorState) -> bool {
    super::super::editor_navigation::search_available(state)
        && state.editor_ui.editor_navigation.view.is_none()
        && TopBar::for_editor_ui(&state.editor_ui).file_controls_visible()
}

fn node(role: Role, label: &str, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node.set_bounds(accesskit::Rect::new(
        rect.origin.x as f64,
        rect.origin.y as f64,
        (rect.origin.x + rect.size.x) as f64,
        (rect.origin.y + rect.size.y) as f64,
    ));
    node
}

pub(crate) fn extend_accessibility(
    tree: &mut TreeUpdate,
    state: &EditorState,
    anchor: Rect,
    (w, h): (f32, f32),
) {
    if !available(state) {
        return;
    }
    let ui = &state.editor_ui;
    let label = op_i18n::translate(ui.effective_locale(), "a11y.fileMenu");
    let trigger = NodeId(FILE_MENU_TRIGGER_ID);
    let root = NodeId(FILE_MENU_ID);
    let mut button = node(Role::Button, label, anchor);
    button.add_action(Action::Focus);
    button.add_action(Action::Click);
    button.set_expanded(ui.file_menu_open);
    let Some((_, header)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == 5000) else {
        return;
    };
    header.push_child(trigger);
    if ui.file_menu_open {
        button.set_controls(vec![root]);
        let frame_count = op_editor_core::export_batch::selected_frame_count(state);
        let file = FileMenu::from_editor_ui(ui, 0).with_selected_frames(frame_count);
        let panel = file.rect_in(anchor, w, h);
        let mut menu = node(Role::Menu, label, panel);
        for (item, rect) in file.slots(panel) {
            let Item::Action(row) = item else { continue };
            let Some(rect) = super::clipped(panel, rect) else {
                continue;
            };
            let Some(choice) = file.choice_for_row(row) else {
                continue;
            };
            let id = NodeId(ROW_ID + row as u64);
            let mut item = node(Role::MenuItem, &file.label(choice), rect);
            item.add_action(Action::Focus);
            item.add_action(Action::Click);
            if ui.file_menu.hover == Some(row) {
                menu.set_active_descendant(id);
            }
            menu.push_child(id);
            tree.nodes.push((id, item));
        }
        tree.nodes[0].1.push_child(root);
        tree.nodes.push((root, menu));
        tree.focus = root;
    } else if ui.file_menu_return_focus {
        tree.focus = trigger;
    }
    tree.nodes.push((trigger, button));
}

pub(crate) fn semantic_action(
    state: &mut EditorState,
    id: u64,
    focus: bool,
    anchor: Rect,
    (w, h): (f32, f32),
) -> Option<FileMenuKey> {
    let ui = &mut state.editor_ui;
    if !ui.file_menu_open || !is_file_menu_id(id) {
        return None;
    }
    let index = usize::try_from(id.checked_sub(ROW_ID)?).ok()?;
    let menu = FileMenu::from_editor_ui(ui, 0);
    let rect = menu.rect_in(anchor, w, h);
    menu.visible_row_rect(rect, index)?;
    let action = menu.choice_for_row(index)?;
    if focus {
        ui.file_menu.hover = Some(index);
        Some(FileMenuKey::Handled)
    } else {
        Some(FileMenuKey::Run(action))
    }
}
