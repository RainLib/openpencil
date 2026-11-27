use accesskit::{Action, NodeId, Role, TreeUpdate};
use op_editor_core::{EditorState, StatusBarButton};

use super::{
    accessibility::node,
    layout::{Motion, Surface},
    run, search_available, visual_view, Outcome, View,
};
use crate::{widgets::StatusBar, Rect};

pub const ZOOM_TRIGGER_ID: u64 = 43_510;
pub const ZOOM_MENU_ID: u64 = 43_511;
const ROW_ID: u64 = 43_520;

pub fn is_zoom_menu_id(id: u64) -> bool {
    matches!(id, ZOOM_TRIGGER_ID | ZOOM_MENU_ID) || (ROW_ID..ROW_ID + 7).contains(&id)
}

pub(crate) fn extend_zoom_menu(
    tree: &mut TreeUpdate,
    state: &EditorState,
    w: f32,
    h: f32,
    now: u64,
    status_rect: Rect,
) {
    if !search_available(state) {
        return;
    }
    let bar = StatusBar::for_editor(state);
    let Some(parent) = tree.nodes.iter().position(|(id, _)| id.0 == bar.id.0) else {
        return;
    };
    let Some(anchor) = bar.control_rect(status_rect, StatusBarButton::ZoomMenu) else {
        return;
    };
    let trigger = NodeId(ZOOM_TRIGGER_ID);
    let root = NodeId(ZOOM_MENU_ID);
    let nav = &state.editor_ui.editor_navigation;
    let open = nav.view == Some(View::Zoom);
    let mut button = node(Role::Button, &format!("{}%", bar.zoom_percent), anchor);
    button.add_action(Action::Click);
    button.set_expanded(open);
    tree.nodes[parent].1.push_child(trigger);
    if visual_view(state, now) == Some(View::Zoom) {
        if let (Some(surface), Some(motion)) = (
            Surface::new(state, View::Zoom, w, h),
            Motion::for_view(state, View::Zoom, now),
        ) {
            let transform = |r| surface.present_rect(r, motion);
            let mut menu = node(Role::Menu, "Zoom", transform(surface.card));
            if open {
                button.set_controls(vec![root]);
                for (i, row) in surface.rows.iter().enumerate() {
                    let Some(rect) = surface.visible_row_rect(i) else {
                        continue;
                    };
                    let id = NodeId(ROW_ID + i as u64);
                    let mut item = node(Role::MenuItem, &row.label, transform(rect));
                    if row.enabled() {
                        item.add_action(Action::Click);
                        item.add_action(Action::Focus);
                        if i == nav.active {
                            menu.set_active_descendant(id);
                        }
                    } else {
                        item.set_disabled();
                        item.set_description(row.disabled_reason.unwrap_or_default());
                    }
                    menu.push_child(id);
                    tree.nodes.push((id, item));
                }
            }
            tree.nodes[0].1.push_child(root);
            tree.nodes.push((root, menu));
            tree.focus = root;
        }
    }
    tree.nodes.push((trigger, button));
}

pub(super) fn action(
    state: &mut EditorState,
    id: u64,
    focus: bool,
    w: f32,
    h: f32,
    now: u64,
) -> Option<Outcome> {
    let index = usize::try_from(id.checked_sub(ROW_ID)?).ok()?;
    let view = Surface::new(state, View::Zoom, w, h)?;
    let row = view.rows.get(index)?;
    view.visible_row_rect(index)?;
    if !row.enabled() {
        return Some(Outcome::Handled);
    }
    if focus {
        state.editor_ui.editor_navigation.active = index;
        Some(Outcome::Handled)
    } else {
        Some(run(state, Some(row), now))
    }
}
