//! Expose the real painted picker controls and its swatch return target.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::primary_gradient::{self as model, StopColorFormat};
use op_editor_core::EditorState;

use super::{flow, Layout};
use crate::widgets::{editor_navigation_host::NavigationHost, PropertyPanel};
use crate::Rect;

const BASE: u64 = 0x0006_0000_0000_0000;
const FORMAT: u64 = BASE;
const OPTIONS: u64 = BASE + 1;
const FIRST_OPTION: u64 = BASE + 2;
const FIRST_SWATCH: u64 = BASE + 16;

pub fn is_control(id: u64) -> bool {
    id >> 48 == BASE >> 48 && id != OPTIONS
}

fn node(role: Role, name: impl Into<Box<str>>, r: Rect) -> Node {
    let mut n = Node::new(role);
    n.set_label(name);
    n.set_bounds(accesskit::Rect::new(
        f64::from(r.origin.x),
        f64::from(r.origin.y),
        f64::from(r.origin.x + r.size.x),
        f64::from(r.origin.y + r.size.y),
    ));
    if role != Role::ListBox {
        n.add_action(Action::Focus);
        n.add_action(Action::Click);
    }
    n
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &PropertyPanel,
    inspector: Rect,
    w: f32,
    h: f32,
) {
    let Some(view) = Layout::from_editor(state, panel, inspector, w, h) else {
        return;
    };
    let ui = model::session(state).unwrap();
    let mut children = Vec::new();
    if let Some(i) = ui.nested_stop.filter(|&i| i < view.count) {
        let g = view.nested(i);
        let combo = NodeId(FORMAT);
        let list = NodeId(OPTIONS);
        let mut control = node(Role::ComboBox, "Stop color format", g.format);
        control.set_value(ui.color_format.name());
        control.set_expanded(ui.format_menu.is_some());
        if let Some(highlight) = ui.format_menu {
            control.set_controls(vec![list]);
            let mut options = Vec::new();
            for (i, format) in StopColorFormat::ALL.into_iter().enumerate() {
                let id = NodeId(FIRST_OPTION + i as u64);
                let mut option = node(Role::ListBoxOption, format.name(), g.format_option(i));
                option.set_selected(format == ui.color_format);
                if highlight == format {
                    tree.focus = id;
                }
                options.push(id);
                tree.nodes.push((id, option));
            }
            let mut menu = node(Role::ListBox, "Stop color formats", g.format_menu);
            menu.set_children(options);
            children.push(list);
            tree.nodes.push((list, menu));
        } else if ui.format_focus {
            tree.focus = combo;
        }
        children.push(combo);
        tree.nodes.push((combo, control));
    } else {
        for i in view.rows() {
            let r = view.row(i).swatch;
            let center = crate::Point2D::new(r.origin.x + 8.0, r.origin.y + 8.0);
            if !view.row_list().contains(center) {
                continue;
            }
            let id = NodeId(FIRST_SWATCH + i as u64);
            if ui.swatch_focus == Some(i) {
                tree.focus = id;
            }
            children.push(id);
            tree.nodes
                .push((id, node(Role::Button, format!("Stop {} color", i + 1), r)));
        }
    }
    if let Some((_, n)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        let mut all = n.children().to_vec();
        all.extend(children);
        n.set_children(all);
    }
}

pub(crate) fn host_action(
    host: &mut impl NavigationHost,
    target: u64,
    focus: bool,
) -> Option<bool> {
    if !is_control(target) {
        return None;
    }
    let state = host.navigation_state();
    let Some(ui) = model::session(state) else {
        return Some(false);
    };
    let nested = ui.nested_stop.is_some();
    let changed = if target == FORMAT && nested {
        if focus {
            !ui.format_focus && flow::focus_format(state)
        } else {
            flow::focus_format(state) && flow::activate_focused(state)
        }
    } else if let Some(format) = usize::try_from(target.saturating_sub(FIRST_OPTION))
        .ok()
        .and_then(|i| StopColorFormat::ALL.get(i))
        .copied()
        .filter(|_| target >= FIRST_OPTION && nested && ui.format_menu.is_some())
    {
        if focus {
            let ui = state.ui.gradient_inspector.as_mut().unwrap();
            ui.format_menu.replace(format) != Some(format)
        } else {
            model::set_color_format(state, format)
        }
    } else if let Some(i) = target
        .checked_sub(FIRST_SWATCH)
        .and_then(|i| usize::try_from(i).ok())
        .filter(|&i| !nested && model::stops(state).is_some_and(|stops| i < stops.len()))
    {
        model::discard_draft(state);
        let ui = state.ui.gradient_inspector.as_mut().unwrap();
        let changed = ui.swatch_focus.replace(i) != Some(i);
        if focus {
            changed
        } else {
            flow::activate_focused(state)
        }
    } else {
        false
    };
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}
