//! Stable names and bounds for the same controls painted on the rail.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};

use super::*;

pub fn is_asset_control(id: u64) -> bool {
    super::input::is_control(id)
}

fn node(role: Role, rect: Rect, label: &str, interactive: bool) -> Node {
    let mut node = Node::new(role);
    node.set_bounds(accesskit::Rect::new(
        f64::from(rect.origin.x),
        f64::from(rect.origin.y),
        f64::from(rect.origin.x + rect.size.x),
        f64::from(rect.origin.y + rect.size.y),
    ));
    node.set_label(label);
    if interactive {
        node.add_action(Action::Focus);
        node.add_action(Action::Click);
    }
    node
}

pub fn extend(tree: &mut TreeUpdate, state: &EditorState, rail: Rect, now: u64) {
    if !available(state, now) {
        return;
    }
    let Some(panel) = Panel::new(state, rail) else {
        return;
    };
    let mut controls = Vec::new();
    let ui = &state.editor_ui.left_assets;
    let in_scope = ui.scope == Some(state.document_generation());
    if let Some(rect) = panel.search {
        let mut search = node(Role::TextInput, rect, t(state, "leftAssets.search"), true);
        search.set_value(if in_scope { ui.search.text() } else { "" });
        controls.push((NodeId(SEARCH_ID), search));
    }
    for (row, rect) in panel.visible_rows() {
        if matches!(row.item, Item::CreateHint) {
            if let Some(hint) = panel.clip_to_list(Row::hint_rect(rect)) {
                controls.push((
                    NodeId(CREATE_HINT_ID),
                    node(Role::Label, hint, &row.title, false),
                ));
            }
            continue;
        }
        if let Item::LinkedLibrary(alias) = &row.item {
            let text = format!("{} · {}", row.title, row.detail.as_deref().unwrap_or(""));
            controls.push((
                NodeId(linked::row_id(true, alias)),
                node(
                    Role::Label,
                    panel.clip_to_list(rect).expect("visible row"),
                    &text,
                    false,
                ),
            ));
            continue;
        }
        if let Item::MissingLibrary {
            alias,
            relative_uri,
            target: None,
        } = &row.item
        {
            let text = format!(
                "{relative_uri} ({alias}) · {}",
                t(state, "leftAssets.unavailableLibrary")
            );
            controls.push((
                NodeId(linked::row_id(true, alias)),
                node(
                    Role::Label,
                    panel.clip_to_list(rect).expect("visible row"),
                    &text,
                    false,
                ),
            ));
            continue;
        }
        let Some(id) = row.item.id() else {
            continue;
        };
        let Some(bounds) = row
            .target_rect(rect)
            .and_then(|rect| panel.clip_to_list(rect))
        else {
            continue;
        };
        let label = match row.item {
            Item::LinkedHeading(_) => t(state, "leftAssets.importLinkedPen").to_owned(),
            Item::Origin(_) if super::input::browser_library(state) => row.title.clone(),
            Item::Origin(_) => {
                t(state, "leftAssets.insertInstance").replace("{{name}}", &row.title)
            }
            Item::Kit(_) => t(state, "leftAssets.browseKit").replace("{{name}}", &row.title),
            _ => row.title.clone(),
        };
        let blocked = matches!(row.item, Item::Create(false))
            || super::input::browser_library(state) && matches!(row.item, Item::Origin(_));
        let mut control = node(Role::Button, bounds, &label, !blocked);
        if blocked {
            control.set_disabled();
        }
        if let Item::Origin(ComponentOrigin::Linked(target)) = &row.item {
            control.set_description(target.as_str());
        }
        if let Item::MissingLibrary { relative_uri, .. } = &row.item {
            control.set_description(format!(
                "{} · {relative_uri}",
                t(state, "leftAssets.unavailableLibrary")
            ));
            control.set_has_popup(accesskit::HasPopup::Dialog);
        }
        controls.push((NodeId(id), control));
    }
    let tab = state.editor_ui.slides_panel.tab;
    let labels = slides_panel_flow::tab_row_desc(state);
    let mut group = node(Role::Group, panel.body, labels.label(tab), false);
    group.set_children(controls.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    if in_scope && !state.chat.focused && state.ui.property_focus.is_none() {
        if let Some((id, _)) = controls.iter().find(|(id, _)| ui.focus == Some(id.0)) {
            tree.focus = *id;
        }
    }
    if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == 0) {
        let mut children = root.children().to_vec();
        let after_tabs = children
            .iter()
            .position(|id| id.0 == crate::workspace_accessibility::LIBRARIES_TAB_ID)
            .map_or(1, |index| index + 1);
        children.insert(after_tabs, NodeId(LIST_ID));
        root.set_children(children);
    }
    tree.nodes.push((NodeId(LIST_ID), group));
    tree.nodes.extend(controls);
}
