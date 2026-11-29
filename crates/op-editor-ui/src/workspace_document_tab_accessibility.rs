//! Native tab identities and AX roles derived from the painted strip layout.

use super::{ChromeButton, ChromeControl, TopBar, TopBarButton as B};
use crate::widgets::editor_state_ext::translate;
use crate::{Point2D, Rect};
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::{document_tabs::DocumentTabId, EditorUiState};

const BASE: u64 = 0x000E_0000_0000_0000;
const MORE: u64 = BASE + (1 << 33);
const TAB_LIST: u64 = MORE + 1;

pub(super) fn owns(button: B) -> bool {
    matches!(
        button,
        B::ActivateDocumentTab(_) | B::CloseDocumentTab(_) | B::MoreDocumentTabs
    )
}

pub(super) fn id(button: B) -> u64 {
    match button {
        B::ActivateDocumentTab(id) => BASE + u64::from(id.0) * 2,
        B::CloseDocumentTab(id) => BASE + u64::from(id.0) * 2 + 1,
        B::MoreDocumentTabs => MORE,
        _ => unreachable!("not a document tab control"),
    }
}

pub(super) fn button_for_id(id: u64) -> Option<B> {
    if id == MORE {
        return Some(B::MoreDocumentTabs);
    }
    if !(BASE..MORE).contains(&id) {
        return None;
    }
    let offset = id - BASE;
    let tab = DocumentTabId((offset >> 1) as u32);
    Some(if offset & 1 == 0 {
        B::ActivateDocumentTab(tab)
    } else {
        B::CloseDocumentTab(tab)
    })
}

pub(super) fn append_controls(
    buttons: &mut Vec<ChromeButton>,
    bar: &TopBar,
    top: Rect,
    ui: &EditorUiState,
) {
    let Some(layout) = bar.document_tabs_layout(top) else {
        return;
    };
    for tab in layout.tabs {
        let mut activate = ChromeButton::new(
            ChromeControl::TopBar(B::ActivateDocumentTab(tab.document.id)),
            tab.activate,
            tab.document.title.clone(),
        );
        activate.expanded = tab.active;
        activate.description = tab.document.edited.then(|| translate(ui, "topbar.edited"));
        buttons.push(activate);
        buttons.push(ChromeButton::new(
            ChromeControl::TopBar(B::CloseDocumentTab(tab.document.id)),
            tab.close,
            format!("{} {}", translate(ui, "common.close"), tab.document.title),
        ));
    }
    if let Some((rect, action)) = layout.overflow {
        buttons.push(ChromeButton::new(
            ChromeControl::TopBar(B::MoreDocumentTabs),
            rect,
            translate(ui, action.label_key()),
        ));
    }
}

pub(super) fn access_node(control: &ChromeButton, button: B) -> Node {
    let selected = matches!(button, B::ActivateDocumentTab(_));
    let mut node = Node::new(if selected { Role::Tab } else { Role::Button });
    node.set_label(control.label.as_ref());
    node.add_action(Action::Click);
    node.add_action(Action::Focus);
    if selected {
        node.set_selected(control.expanded);
    }
    if let Some(description) = control.description {
        node.set_description(description);
    }
    node
}

pub(crate) fn group(tree: &mut TreeUpdate, buttons: &[ChromeButton], ui: &EditorUiState) {
    let placed: Vec<_> = buttons
        .iter()
        .filter(|button| {
            matches!(
                button.control,
                ChromeControl::TopBar(B::ActivateDocumentTab(_) | B::CloseDocumentTab(_))
            )
        })
        .collect();
    let Some((first, last)) = placed.first().zip(placed.last()) else {
        return;
    };
    let list = NodeId(TAB_LIST);
    let mut node = Node::new(Role::TabList);
    node.set_label(translate(ui, "topbar.documentTabs"));
    node.set_bounds(crate::accessibility::to_accesskit_rect(Rect {
        origin: first.rect.origin,
        size: Point2D::new(
            last.rect.origin.x + last.rect.size.x - first.rect.origin.x,
            first.rect.size.y,
        ),
    }));
    node.set_children(
        placed
            .iter()
            .map(|button| NodeId(super::control_id(button.control).0))
            .collect::<Vec<_>>(),
    );
    let root = &mut tree.nodes[0].1;
    let mut children = root.children().to_vec();
    if let Some(index) = children.iter().position(|id| *id == node.children()[0]) {
        children.splice(index..index + placed.len(), [list]);
        root.set_children(children);
        tree.nodes.push((list, node));
    }
}
