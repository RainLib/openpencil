//! Accessibility targets use the same animated rectangles as pointer input.

use accesskit::{Action, Node, NodeId, Role, Toggled, TreeUpdate};
use op_editor_core::editor_ui_state::run_settings::{RunChildKind, RunControl as Control};
use op_editor_core::{chat::IterationMode, EditorState, MAX_VARIANT_COUNT};

use super::layout::{self, Row};
use super::{
    activate, exploration_label, model_label, model_selection, models, set_focus, tr,
    whole_versions,
};
use crate::Rect;

pub const TRIGGER_ID: u64 = 43_000;
pub const ROOT_ID: u64 = 43_001;
pub const CHILD_ID: u64 = 43_002;
pub const SEARCH_ID: u64 = 43_003;
const MODEL_OPTIONS: u64 = 43_004;
const COUNT: u64 = 43_010;
const SPLIT: u64 = 43_020;
const VERSIONS: u64 = 43_021;
const EXPLORE: u64 = 43_022;
const RESET: u64 = 43_023;
const EXPLORE_OPTIONS: u64 = 43_030;
const VERSION: u64 = 43_040;
const ITERATION: u64 = 43_050;
const MODEL: u64 = 44_000;
const LAST: u64 = MODEL + 20_000;

pub fn control_id(control: Control) -> u64 {
    match control {
        Control::Trigger => TRIGGER_ID,
        Control::Search => SEARCH_ID,
        Control::Count(n) => COUNT + u64::from(n),
        Control::SplitScreens => SPLIT,
        Control::WholeVersions => VERSIONS,
        Control::Explore => EXPLORE,
        Control::ExploreOption(n) => EXPLORE_OPTIONS + u64::from(n),
        Control::Iteration(mode) => ITERATION + mode.index() as u64,
        Control::Version(slot) => VERSION + slot as u64,
        Control::ResetModels => RESET,
        Control::Model(index) => MODEL + index as u64,
    }
}

fn target(id: u64) -> Option<Control> {
    Some(match id {
        TRIGGER_ID => Control::Trigger,
        SEARCH_ID => Control::Search,
        n if (COUNT + 1..=COUNT + 6).contains(&n) => Control::Count((n - COUNT) as u32),
        SPLIT => Control::SplitScreens,
        VERSIONS => Control::WholeVersions,
        EXPLORE => Control::Explore,
        n if (EXPLORE_OPTIONS..EXPLORE_OPTIONS + u64::from(MAX_VARIANT_COUNT)).contains(&n) => {
            Control::ExploreOption((n - EXPLORE_OPTIONS) as u8)
        }
        n if (VERSION..VERSION + u64::from(MAX_VARIANT_COUNT)).contains(&n) => {
            Control::Version((n - VERSION) as usize)
        }
        n if (ITERATION..ITERATION + 3).contains(&n) => {
            Control::Iteration(IterationMode::ALL[(n - ITERATION) as usize])
        }
        RESET => Control::ResetModels,
        n if (MODEL..LAST).contains(&n) => Control::Model((n - MODEL) as usize),
        _ => return None,
    })
}

fn node(role: Role, label: impl Into<String>, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(label.into());
    node.set_bounds(accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    ));
    node
}

fn control(state: &EditorState, row: Row, projected: Rect, child: Option<RunChildKind>) -> Node {
    let Row {
        control, enabled, ..
    } = row;
    let (role, label) = match control {
        Control::Trigger => (Role::Button, tr(state, "ai.team.runSettings").into()),
        Control::Count(n) => (
            Role::Button,
            format!("{} · {n}", tr(state, "ai.team.parallel")),
        ),
        Control::SplitScreens => (Role::Button, tr(state, "ai.team.divide").into()),
        Control::WholeVersions => (Role::Button, tr(state, "ai.team.versions").into()),
        Control::Explore => (
            Role::ComboBox,
            format!(
                "{} · {}",
                tr(state, "ai.team.sequential"),
                exploration_label(state, state.chat.sequential_exploration_count())
            ),
        ),
        Control::ExploreOption(0) => (Role::ListBoxOption, tr(state, "ai.team.off").into()),
        Control::ExploreOption(n) => (Role::ListBoxOption, n.to_string()),
        Control::Iteration(mode) => (Role::Button, tr(state, mode.key()).into()),
        Control::Version(slot) => (
            Role::ComboBox,
            format!(
                "{} · {}",
                op_editor_core::variant_letter(slot),
                model_label(state, slot)
            ),
        ),
        Control::ResetModels => (Role::Button, tr(state, "ai.team.resetVersionModels").into()),
        Control::Search => (Role::TextInput, tr(state, "ai.searchModels").into()),
        Control::Model(index) => (
            Role::ListBoxOption,
            models(state)
                .into_iter()
                .find(|row| row.index == index)
                .map_or(String::new(), |row| row.label),
        ),
    };
    let mut n = node(role, label, projected);
    if enabled {
        n.add_action(Action::Focus);
        n.add_action(Action::Click);
    } else {
        n.set_disabled();
    }
    let ui = &state.editor_ui;
    let expanded = |target| {
        ui.run_settings
            .child
            .is_some_and(|c| c.open && c.kind.opener() == target)
    };
    let toggled = match control {
        Control::Trigger => {
            n.set_expanded(ui.parallel_agents_picker_open);
            if super::visible(state) {
                n.push_controlled(NodeId(ROOT_ID));
            }
            Some(ui.parallel_agents_picker_open)
        }
        Control::Count(n) => {
            Some(state.chat.sequential_exploration_count() == 0 && state.chat.agent_team_size == n)
        }
        Control::SplitScreens => {
            Some(state.chat.sequential_exploration_count() == 0 && !whole_versions(state))
        }
        Control::WholeVersions => {
            Some(state.chat.sequential_exploration_count() == 0 && whole_versions(state))
        }
        Control::Explore | Control::Version(_) => {
            n.set_expanded(expanded(control));
            if expanded(control) {
                n.push_controlled(NodeId(if control == Control::Explore {
                    CHILD_ID
                } else {
                    MODEL_OPTIONS
                }));
            }
            None
        }
        Control::ExploreOption(index) => {
            n.set_selected(index == state.chat.sequential_exploration_count().saturating_sub(1));
            None
        }
        Control::Iteration(mode) => {
            n.set_description(tr(state, "ai.team.iterationMode"));
            Some(enabled && state.chat.iteration_mode == mode)
        }
        Control::Model(index) => {
            let selected = match child {
                Some(RunChildKind::Version(slot)) => model_selection(state, slot) == Some(index),
                _ => false,
            };
            n.set_selected(selected);
            None
        }
        _ => None,
    };
    if let Some(toggled) = toggled {
        n.set_toggled(if toggled {
            Toggled::True
        } else {
            Toggled::False
        });
    }
    n
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    composer: Rect,
    viewport: (f32, f32),
    now: u64,
) {
    let Some((trigger, enabled)) = layout::trigger_bounds(state, composer) else {
        return;
    };
    let Some(window) = tree.tree.as_ref().map(|tree| tree.root) else {
        return;
    };
    let Some((_, window)) = tree.nodes.iter_mut().find(|(id, _)| *id == window) else {
        return;
    };
    let mut children = window.children().to_vec();
    let place = children
        .iter()
        .position(|node| node.0 == crate::accessibility_regions::AI_CHAT_WIDGET_ID)
        .map_or(children.len(), |i| i + 1);
    children.insert(place, NodeId(TRIGGER_ID));
    let layout = layout::resolve(state, composer, viewport, now);
    if layout.is_some() {
        children.push(NodeId(ROOT_ID));
    }
    window.set_children(children);
    let row = Row {
        control: Control::Trigger,
        rect: trigger,
        enabled,
    };
    tree.nodes
        .push((NodeId(TRIGGER_ID), control(state, row, trigger, None)));
    let Some(layout) = layout else {
        if enabled && state.editor_ui.run_settings.focus == Some(Control::Trigger) {
            tree.focus = NodeId(TRIGGER_ID);
        }
        return;
    };
    let mut dialog = node(
        Role::Dialog,
        tr(state, "ai.team.runSettings"),
        layout.root.frame(layout.root.rect),
    );
    dialog.set_modal();
    let mut controls = Vec::with_capacity(layout.rows.len() + 1);
    for row in layout.rows {
        let id = NodeId(control_id(row.control));
        controls.push(id);
        tree.nodes
            .push((id, control(state, row, layout.root.frame(row.rect), None)));
    }
    if let Some(child) = layout.child {
        let exploration = child.kind == RunChildKind::Explore;
        let label = if exploration {
            tr(state, "ai.team.sequential")
        } else {
            tr(state, "ai.team.versionModels")
        };
        let area = child.popup.frame(child.popup.rect);
        let mut list = node(Role::ListBox, label, area);
        let mut items = Vec::new();
        let mut input = None;
        for row in child.rows {
            let id = NodeId(control_id(row.control));
            if row.control == Control::Search {
                input = Some(id);
            } else {
                items.push(id);
            }
            tree.nodes.push((
                id,
                control(state, row, child.popup.frame(row.rect), Some(child.kind)),
            ));
        }
        list.set_children(items);
        controls.push(NodeId(CHILD_ID));
        if let Some(input) = input {
            let mut menu = node(Role::Group, label, area);
            let options = NodeId(MODEL_OPTIONS);
            menu.set_children(vec![input, options]);
            tree.nodes.push((options, list));
            tree.nodes.push((NodeId(CHILD_ID), menu));
        } else {
            tree.nodes.push((NodeId(CHILD_ID), list));
        }
    }
    dialog.set_children(controls);
    tree.nodes.push((NodeId(ROOT_ID), dialog));
    let focus = state
        .editor_ui
        .run_settings
        .focus
        .map_or(ROOT_ID, control_id);
    tree.focus = if tree.nodes.iter().any(|(id, _)| id.0 == focus) {
        NodeId(focus)
    } else {
        NodeId(ROOT_ID)
    };
}

pub fn action(
    state: &mut EditorState,
    id: u64,
    is_focus: bool,
    composer: Rect,
    size: (f32, f32),
    now: u64,
) -> Option<bool> {
    let control = target(id)?;
    if control == Control::Trigger {
        if layout::trigger(state, composer).is_none() {
            return Some(false);
        }
        if !is_focus {
            activate(state, control, now);
        } else if !super::visible(state) {
            if super::super::ai_chat_pinned_composer::available(state) {
                state.chat.focused = false;
            }
            set_focus(state, control, now);
        }
        state.editor_ui.run_settings.keyboard_focus = true;
        return Some(true);
    }
    let Some(layout) = layout::resolve(state, composer, size, now) else {
        return Some(false);
    };
    if !state.editor_ui.parallel_agents_picker_open
        || state
            .editor_ui
            .run_settings
            .child
            .is_some_and(|child| !child.open)
    {
        return Some(false);
    }
    let rows = layout
        .child
        .as_ref()
        .map_or(layout.rows.as_slice(), |child| child.rows.as_slice());
    if !rows.iter().any(|row| row.control == control && row.enabled) {
        return Some(false);
    }
    set_focus(state, control, now);
    state.editor_ui.run_settings.keyboard_focus = true;
    if !is_focus {
        activate(state, control, now);
    }
    Some(true)
}
