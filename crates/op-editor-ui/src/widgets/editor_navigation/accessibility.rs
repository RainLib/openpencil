use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{EditorState, ToolbarAction};

use super::{
    dismiss,
    layout::{Motion, Surface},
    rows::t,
    run, search_available, visual_view, Outcome, View,
};
use crate::{accessibility_regions::TOOLBAR_WIDGET_ID, widgets::Toolbar, Rect};

pub const EDITOR_NAV_PANEL_ID: u64 = 43_200;
pub const EDITOR_NAV_INPUT_ID: u64 = 43_201;
const RESULTS: u64 = 43_202;
const CLOSE: u64 = 43_203;
const EMPTY: u64 = 43_204;
const COMMAND_TRIGGER: u64 = 43_205;
const FIND_TRIGGER: u64 = 43_206;
const FIRST_ROW: u64 = 43_220;

pub(crate) fn trigger_view(id: u64) -> Option<View> {
    match id {
        COMMAND_TRIGGER => Some(View::Commands),
        FIND_TRIGGER => Some(View::Layers),
        super::ZOOM_TRIGGER_ID => Some(View::Zoom),
        _ => None,
    }
}

pub(super) fn node(role: Role, label: &str, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node.set_bounds(accesskit::Rect {
        x0: rect.origin.x.into(),
        y0: rect.origin.y.into(),
        x1: (rect.origin.x + rect.size.x).into(),
        y1: (rect.origin.y + rect.size.y).into(),
    });
    node
}

pub(crate) fn extend_accessibility(
    tree: &mut TreeUpdate,
    state: &EditorState,
    w: f32,
    h: f32,
    now: u64,
    toolbar_rect: Rect,
) {
    if !search_available(state) {
        return;
    }
    let nav = &state.editor_ui.editor_navigation;
    let own = nav.view;
    let view = visual_view(state, now).filter(|v| *v != View::Zoom);
    if let Some(view) = view {
        let Some(surface) = Surface::new(state, view, w, h) else {
            return;
        };
        let Some(motion) = Motion::for_view(state, view, now) else {
            return;
        };
        let transform = |rect| surface.scale_rect(rect, motion.scale);
        let active = own == Some(view);
        let commands = view == View::Commands;
        let panel_id = NodeId(EDITOR_NAV_PANEL_ID);
        let input_id = NodeId(EDITOR_NAV_INPUT_ID);
        let list_id = NodeId(RESULTS);
        let mut panel = node(
            if commands { Role::Dialog } else { Role::Search },
            t(
                state,
                if commands {
                    "editorRail.commands"
                } else {
                    "editorRail.findLayers"
                },
            ),
            transform(surface.card),
        );
        if active && commands {
            panel.set_modal();
            tree.nodes.truncate(1);
            tree.nodes[0].1.set_children(vec![panel_id]);
        } else {
            tree.nodes[0].1.push_child(panel_id);
        }
        if active {
            let input_label = t(
                state,
                if commands {
                    "editorRail.searchActions"
                } else {
                    "editorRail.findLayers"
                },
            );
            let mut input = node(
                Role::EditableComboBox,
                input_label,
                transform(surface.input_rect()),
            );
            input.add_action(Action::Focus);
            input.set_value(nav.input.text());
            input.set_expanded(true);
            input.set_controls(vec![list_id]);
            let mut result_children = Vec::new();
            for (index, row) in surface.rows.iter().enumerate() {
                let Some(rect) = surface.visible_row_rect(index) else {
                    continue;
                };
                let id = NodeId(FIRST_ROW + index as u64);
                let mut option = node(Role::ListBoxOption, &row.label, transform(rect));
                option.set_selected(nav.active == index && row.enabled());
                if row.enabled() {
                    option.add_action(Action::Click);
                    option.add_action(Action::Focus);
                    if nav.active == index {
                        input.set_active_descendant(id);
                    }
                } else {
                    option.set_disabled();
                    option.set_description(row.disabled_reason.unwrap_or_default());
                }
                result_children.push(id);
                tree.nodes.push((id, option));
            }
            let mut list = node(
                Role::ListBox,
                if commands { "Actions" } else { "Results" },
                transform(surface.body),
            );
            list.set_children(result_children);
            panel.set_children(vec![input_id, list_id]);
            tree.nodes.extend([(input_id, input), (list_id, list)]);
            if surface.rows.is_empty() {
                let key = if commands {
                    "editorRail.noActionsMatch"
                } else if nav.input.text().trim().is_empty() {
                    "editorRail.layerSearchHelp"
                } else {
                    "editorRail.noLayersMatch"
                };
                panel.push_child(NodeId(EMPTY));
                tree.nodes.push((
                    NodeId(EMPTY),
                    node(Role::Status, t(state, key), transform(surface.body)),
                ));
            }
            if !commands {
                let mut close = node(
                    Role::Button,
                    "Close Find layers",
                    transform(surface.close_rect()),
                );
                close.add_action(Action::Click);
                panel.push_child(NodeId(CLOSE));
                tree.nodes.push((NodeId(CLOSE), close));
            }
            tree.focus = input_id;
        }
        tree.nodes.push((panel_id, panel));
    }
    let Some(toolbar_index) = tree
        .nodes
        .iter()
        .position(|(id, _)| id.0 == TOOLBAR_WIDGET_ID)
    else {
        return;
    };
    let toolbar = Toolbar::for_editor(state);
    for (id, action, key) in [
        (
            FIND_TRIGGER,
            ToolbarAction::FindLayers,
            "editorRail.findLayers",
        ),
        (
            COMMAND_TRIGGER,
            ToolbarAction::CommandPalette,
            "editorRail.commands",
        ),
    ] {
        let Some(rect) = toolbar.navigation_action_rect(toolbar_rect, action) else {
            continue;
        };
        let mut trigger = node(Role::Button, t(state, key), rect);
        trigger.add_action(Action::Click);
        trigger.set_expanded(own == trigger_view(id));
        if own == trigger_view(id) {
            trigger.set_controls(vec![NodeId(EDITOR_NAV_PANEL_ID)]);
        }
        let id = NodeId(id);
        tree.nodes[toolbar_index].1.push_child(id);
        tree.nodes.push((id, trigger));
    }
}

pub(crate) fn action_for_node(
    state: &mut EditorState,
    target: u64,
    focus: bool,
    w: f32,
    h: f32,
    now: u64,
) -> Option<Outcome> {
    if search_available(state) {
        if let Some(outcome) =
            crate::widgets::browser_layer_ui::accessibility_action(state, target, focus, w, h)
        {
            return Some(outcome);
        }
    }
    let view = state.editor_ui.editor_navigation.view?;
    if !search_available(state) {
        return None;
    }
    if view == View::Zoom {
        return super::zoom_accessibility::action(state, target, focus, w, h, now);
    }
    match target {
        EDITOR_NAV_INPUT_ID => return focus.then_some(Outcome::Handled),
        CLOSE if view == View::Layers && !focus => {
            dismiss(state, now);
            return Some(Outcome::Handled);
        }
        _ => {}
    }
    let index = usize::try_from(target.checked_sub(FIRST_ROW)?).ok()?;
    let surface = Surface::new(state, view, w, h)?;
    let row = surface.rows.get(index)?;
    surface.visible_row_rect(index)?;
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
