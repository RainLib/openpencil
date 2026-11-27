//! Semantic children of the painted mixed Inspector.
use super::{
    available, choice, contains_rect, current_menu, label, rects, value_label, Edge, PropertyPanel,
    CHOICES, EDGES,
};
use crate::Rect;
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::EditorState;

const FIRST: u64 = 2020;
const GROUP: u64 = 5;

#[derive(Clone, Copy)]
pub(super) enum Target {
    Trigger(Edge),
    List,
    Option(Edge, usize),
    Dismiss,
}

fn base(edge: Edge) -> u64 {
    FIRST + GROUP * u64::from(edge == Edge::Cap)
}

pub(super) fn target(id: u64) -> Option<Target> {
    let n = id.checked_sub(FIRST)?;
    if n >= GROUP * EDGES.len() as u64 {
        return None;
    }
    let edge = *EDGES.get((n / GROUP) as usize)?;
    Some(match n % GROUP {
        0 => Target::Trigger(edge),
        1 => Target::List,
        i => Target::Option(edge, (i - 2) as usize),
    })
}

pub fn owns_focus(id: u64) -> bool {
    matches!(target(id), Some(Target::Trigger(_) | Target::Option(_, _)))
}

fn node(role: Role, label: &str, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node.set_bounds(accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    ));
    node
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &PropertyPanel,
    physical: Rect,
) {
    if !available(state) {
        return;
    }
    let Some(mixed) = &panel.mixed else { return };
    let logical = panel.logical_rect(physical);
    let viewport = panel.scrolling_viewport(logical);
    let Some(rects) = rects(panel, logical, true) else {
        return;
    };
    let popup = current_menu(panel, logical);
    let mut children = Vec::new();
    let project = |rect| panel.physical_rect(logical, rect);

    for (edge, trigger) in rects {
        if !contains_rect(viewport, trigger) {
            continue;
        }
        let trigger_id = NodeId(base(edge));
        let list_id = NodeId(trigger_id.0 + 1);
        let open = popup.is_some_and(|m| m.edge == edge);
        let mut combo = node(Role::ComboBox, label(panel, edge), project(trigger));
        combo.set_value(value_label(panel, &mixed.stroke, edge));
        combo.set_expanded(open);
        if panel.stroke_edges_enabled {
            combo.add_action(Action::Focus);
            combo.add_action(Action::Click);
        } else {
            combo.set_disabled();
        }
        if open {
            combo.set_controls(vec![list_id]);
        }
        tree.nodes.push((trigger_id, combo));
        children.push(trigger_id);
        if panel.stroke_edge_focus == Some((edge, None)) {
            tree.focus = trigger_id;
        }
        if let Some(menu) = popup.filter(|menu| menu.edge == edge) {
            let mut list = node(Role::ListBox, label(panel, edge), project(menu.rect));
            let selected = mixed.stroke.edge_value(edge);
            let mut choices = Vec::new();
            for index in 0..CHOICES {
                let id = NodeId(trigger_id.0 + 2 + index as u64);
                let mut option = node(
                    Role::ListBoxOption,
                    choice(panel, edge, index),
                    project(menu.row(index)),
                );
                option.set_selected(selected == Some(index));
                option.add_action(Action::Focus);
                option.add_action(Action::Click);
                if panel.stroke_edge_focus == Some((edge, Some(index))) {
                    tree.focus = id;
                    list.set_active_descendant(id);
                }
                tree.nodes.push((id, option));
                choices.push(id);
            }
            list.set_children(choices);
            tree.nodes.push((list_id, list));
            children.push(list_id);
        }
    }
    if let Some((_, group)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        let mut all = group.children().to_vec();
        all.extend(children);
        group.set_children(all);
    }
}
