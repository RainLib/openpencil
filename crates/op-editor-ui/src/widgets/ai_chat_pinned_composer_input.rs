//! Professional draft-to-footer keyboard order and real Send / Stop AX dispatch.
//! The other three footer AX targets belong to their existing popup owners.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::{
    pickers::{ComposerContextFocus as Context, ComposerModelFocus as Model},
    run_settings::RunControl,
};
use op_editor_core::EditorState;

use super::{action, footer, AIChatPlaceholder};
use crate::widgets::{editor_navigation_host::NavigationHost, AIChatHit};
use crate::Rect;

pub const ACTION_ID: u64 = 0x0010_0000_0000_0000;
const FOLLOWUP_ID: u64 = ACTION_ID + 1;

/// Only project Run Settings' automatic focus handoff when the tree
/// contains the professional composer.
pub fn pinned_composer_footer_focus(tree: &TreeUpdate) -> bool {
    tree.focus.0 == ACTION_ID
        || (tree.focus.0 == crate::accessibility_regions::RUN_SETTINGS_TRIGGER_ID
            && tree.nodes.iter().any(|(id, _)| id.0 == ACTION_ID))
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Add,
    Run,
    Model,
    Action,
}

fn current(state: &EditorState) -> Option<Target> {
    let ui = &state.editor_ui;
    if ui.pinned_chat_header.focus.is_some() {
        None
    } else if ui.composer_context_focus == Context::Trigger {
        Some(Target::Add)
    } else if ui.run_settings.focus == Some(RunControl::Trigger) {
        Some(Target::Run)
    } else if ui.composer_model_focus == Some(Model::Trigger) {
        Some(Target::Model)
    } else if ui.pinned_composer_action_focused {
        Some(Target::Action)
    } else {
        None
    }
}

fn set_focus(state: &mut EditorState, next: Option<Target>, now: u64) {
    let ui = &mut state.editor_ui;
    ui.pinned_chat_header.dismiss();
    ui.editor_chrome_motion.keyboard_focus = None;
    ui.composer_context_focus = if next == Some(Target::Add) {
        Context::Trigger
    } else {
        Context::Closed
    };
    ui.composer_model_focus = (next == Some(Target::Model)).then_some(Model::Trigger);
    ui.run_settings.focus = (next == Some(Target::Run)).then_some(RunControl::Trigger);
    ui.run_settings.keyboard_focus = next == Some(Target::Run);
    ui.pinned_composer_action_focused = next == Some(Target::Action);
    state.chat.team_keyboard_focus = None;
    state.chat.focused = next.is_none();
    if next.is_none() {
        state.chat.input.touch(now);
    }
}

fn available(state: &EditorState, now: u64) -> bool {
    let ui = &state.editor_ui;
    let menus = crate::widgets::editor_menus::higher_surface(state, now)
        || crate::widgets::editor_menus::layer_open(state)
        || crate::widgets::editor_menus::shape_open(state);
    !menus
        && !ui.pinned_chat_header.menu_open
        && !ui.prompt_center.open
        && !ui.chat_model_picker.open
        && !ui.composer_context_focus.open()
        && !ui.image_panel.search_open
        && !ui.image_panel.generate_open
}

fn execute(host: &mut (impl NavigationHost + ?Sized), hit: AIChatHit, now: u64) -> bool {
    set_focus(host.navigation_state(), None, now);
    let acted = host.navigation_chat_hit(hit);
    // AccessKit and keyboard don't send a pointer release.
    host.navigation_state().editor_ui.pressed_button = None;
    acted
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    dock: Rect,
    key: &str,
    (modified, shift, alt): (bool, bool, bool),
    now: u64,
) -> Option<bool> {
    if modified || alt {
        return None;
    }
    let input_active = host.navigation_input_active();
    let state = host.navigation_state();
    let from_draft = state.chat.focused;
    let current = current(state).filter(|_| !from_draft);
    if (current.is_none() && !(from_draft && key == "Tab" && !shift))
        || !super::available(state)
        || !available(state, now)
        || (input_active && !from_draft)
    {
        return None;
    }
    let panel = AIChatPlaceholder::from_editor(state);
    footer(&panel, dock)?;
    let action = action(&panel);
    let order = [
        (Target::Add, true),
        (Target::Run, !panel.is_streaming()),
        (Target::Model, true),
        (Target::Action, action.is_some()),
    ];
    let next = match (key, current) {
        ("Tab", _) if from_draft && !shift => Some(Target::Add),
        ("Tab", Some(current)) => {
            let pos = order.iter().position(|&(target, _)| target == current)?;
            if shift {
                order[..pos]
                    .iter()
                    .rev()
                    .find_map(|&(target, enabled)| enabled.then_some(target))
            } else if let Some(next) = order[pos + 1..]
                .iter()
                .find_map(|&(target, enabled)| enabled.then_some(target))
            {
                Some(next)
            } else {
                // Continue out of the footer in the host's normal focus order.
                set_focus(state, None, now);
                state.chat.focused = false;
                host.navigation_invalidate();
                return None;
            }
        }
        ("Escape", Some(_)) => None,
        ("Enter" | " ", Some(Target::Action)) if !shift => {
            return Some(action.is_some_and(|hit| execute(host, hit, now)));
        }
        (_, Some(_)) => return Some(true),
        _ => return None,
    };
    set_focus(state, next, now);
    host.navigation_invalidate();
    Some(true)
}

pub(crate) fn extend(tree: &mut TreeUpdate, panel: &AIChatPlaceholder<'_>, dock: Rect) {
    super::super::editor_canvas_conversation::extend(tree, panel, dock);
    let Some(row) = footer(panel, dock) else {
        return;
    };
    let Some(root_id) = tree.tree.as_ref().map(|tree| tree.root) else {
        return;
    };
    let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| *id == root_id) else {
        return;
    };
    let mut children = root.children().to_vec();
    let model = crate::accessibility_regions::composer_model_a11y::TRIGGER;
    let place = children
        .iter()
        .position(|id| id.0 == model)
        .map_or(children.len(), |i| i + 1);
    children.insert(place, NodeId(ACTION_ID));
    if row.followup.is_some() {
        children.insert(place + 1, NodeId(FOLLOWUP_ID));
    }
    root.set_children(children);

    let action = action(panel);
    let key = if action == Some(AIChatHit::Stop) {
        "ai.stopGenerating"
    } else {
        "ai.sendMessage"
    };
    let mut node = Node::new(Role::Button);
    node.set_label(op_i18n::translate(panel.locale, key));
    let r = row.action;
    let end = r.origin + r.size;
    node.set_bounds(accesskit::Rect::new(
        r.origin.x.into(),
        r.origin.y.into(),
        end.x.into(),
        end.y.into(),
    ));
    if action.is_some() {
        node.add_action(Action::Focus);
        node.add_action(Action::Click);
        if panel.action_focused {
            tree.focus = NodeId(ACTION_ID);
        }
    } else {
        node.set_disabled();
    }
    tree.nodes.push((NodeId(ACTION_ID), node));
    if let Some(r) = row.followup {
        let mut n = Node::new(Role::Button);
        n.set_label(op_i18n::translate(panel.locale, "ai.sendMessage"));
        n.set_bounds(accesskit::Rect::new(
            r.origin.x as f64,
            r.origin.y as f64,
            (r.origin.x + r.size.x) as f64,
            (r.origin.y + r.size.y) as f64,
        ));
        if super::draft_sendable(panel) {
            n.add_action(Action::Click);
        } else {
            n.set_disabled();
        }
        tree.nodes.push((NodeId(FOLLOWUP_ID), n));
    }
}

pub(crate) fn host_action(host: &mut impl NavigationHost, id: u64, focus: bool) -> Option<bool> {
    if id == FOLLOWUP_ID {
        let (w, h, now) = host.navigation_metrics();
        let dock = host.navigation_composer(w, h)?;
        let panel = AIChatPlaceholder::from_editor_at(host.navigation_state(), now);
        let available = footer(&panel, dock)?.followup.is_some() && super::draft_sendable(&panel);
        return Some(!focus && available && execute(host, AIChatHit::Send, now));
    }
    if id != ACTION_ID {
        if focus
            && std::mem::take(
                &mut host
                    .navigation_state()
                    .editor_ui
                    .pinned_composer_action_focused,
            )
        {
            host.navigation_invalidate();
        }
        return None;
    }
    let (w, h, now) = host.navigation_metrics();
    let Some(dock) = host.navigation_composer(w, h) else {
        return Some(false);
    };
    let input_active = host.navigation_input_active();
    let state = host.navigation_state();
    if !available(state, now) {
        return Some(false);
    }
    let panel = AIChatPlaceholder::from_editor(state);
    let Some(hit) = footer(&panel, dock).and_then(|_| action(&panel)) else {
        return Some(false);
    };
    if !state.chat.focused && input_active {
        host.navigation_blur();
    }
    if !focus {
        return Some(execute(host, hit, now));
    }
    if host
        .navigation_state()
        .editor_ui
        .pinned_composer_action_focused
    {
        return Some(false);
    }
    set_focus(host.navigation_state(), Some(Target::Action), now);
    host.navigation_invalidate();
    Some(true)
}
