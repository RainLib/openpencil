//! Pointer, keyboard and AccessKit activation for the same header targets.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{ButtonPressTarget, ChatHeaderButton, EditorState};

use super::super::chat_click_flow::{apply_chat_hit, ChatClickStep};
use super::super::editor_navigation_host::NavigationHost;
use super::{
    expansion_key, history, label, title, AIChatHit, AIChatPlaceholder, Control, Header, Point2D,
    Rect,
};

const BASE: u64 = 0x000F_0000_0000_0000;
pub const SESSIONS_ID: u64 = BASE;
pub const EXPAND_ID: u64 = BASE + 1;

pub fn is_control(id: u64) -> bool {
    id >> 48 == BASE >> 48
}

fn node_id(control: Control) -> NodeId {
    NodeId(match control {
        Control::Sessions => SESSIONS_ID,
        Control::Expand => EXPAND_ID,
        Control::New => BASE + 2,
        Control::Previous => BASE + 3,
        Control::Next => BASE + 4,
        Control::Switch(i) => BASE + 6 + i as u64 * 2,
        Control::Close(i) => BASE + 7 + i as u64 * 2,
    })
}

fn present(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    super::super::editor_workspace::active(state)
        && ui.chat_tab_available()
        && ui.chat_pinned()
        && super::super::editor_workspace::sidebar_fraction(state) >= 1.0
}

fn available(state: &EditorState, now: u64) -> bool {
    use super::super::editor_menus;
    let ui = &state.editor_ui;
    present(state)
        && !editor_menus::higher_surface(state, now)
        && !editor_menus::layer_open(state)
        && !editor_menus::shape_open(state)
        && !ui.prompt_center.open
        && !ui.chat_model_picker.open
        && !ui.image_panel.search_open
        && !ui.image_panel.generate_open
        && !super::super::composer_context_menu::open(state)
}

fn focus(state: &mut EditorState, control: Control, now: u64) {
    state.chat.set_draft_preedit("", 0, 0, now);
    state.chat.focused = false;
    state.chat.team_keyboard_focus = None;
    state.editor_ui.run_settings.focus = None;
    state.editor_ui.editor_chrome_motion.keyboard_focus = None;
    state.editor_ui.pinned_chat_header.focus = Some(control);
}

pub(crate) fn activate(state: &mut EditorState, control: Control, now: u64) -> ChatClickStep {
    if !present(state) {
        return ChatClickStep::Clean;
    }
    state.editor_ui.close_chat_model_picker();
    let header = &mut state.editor_ui.pinned_chat_header;
    let (next_focus, action) = match control {
        Control::Sessions => {
            header.menu_open = !header.menu_open;
            header.history_scroll = 0.0;
            (Control::Sessions, None)
        }
        Control::Expand => {
            header.expanded = !header.expanded;
            header.menu_open = header.expanded;
            header.history_scroll = 0.0;
            state.editor_ui.chat_header_hover = None;
            (Control::Expand, None)
        }
        Control::Previous | Control::Next => {
            header.history_scroll = if control == Control::Previous {
                (header.history_scroll - history::PAGE_STEP).max(0.0)
            } else {
                header.history_scroll + history::PAGE_STEP
            };
            (Control::New, None)
        }
        Control::Close(i) => (Control::New, Some(AIChatHit::CloseTab(i))),
        control => {
            header.menu_open = header.expanded;
            let hit = match control {
                Control::New => AIChatHit::NewChat,
                Control::Switch(i) => AIChatHit::SwitchTab(i),
                _ => unreachable!(),
            };
            (Control::Sessions, Some(hit))
        }
    };
    let step = action.map_or(ChatClickStep::Dirty, |hit| apply_chat_hit(state, hit, now));
    focus(state, next_focus, now);
    // Recursive dispatch sets the legacy plus's pressed state for New Chat.
    // Keep feedback on the control that was actually used.
    state.editor_ui.pressed_button = Some(ButtonPressTarget::ChatHeader(ChatHeaderButton::Pinned(
        control,
    )));
    step
}

fn execute(host: &mut (impl NavigationHost + ?Sized), control: Control) -> bool {
    let acted = host.navigation_chat_hit(AIChatHit::PinnedHeader(control));
    // Keyboard and AccessKit have no pointer release to clear this wash.
    host.navigation_state().editor_ui.pressed_button = None;
    acted
}

fn target_at(
    panel: &AIChatPlaceholder<'_>,
    rect: Rect,
    mut visit: impl FnMut(super::Target),
) -> Option<()> {
    let header = Header::new(panel, rect)?;
    header.targets().for_each(&mut visit);
    if let Some(history) = history::History::new(panel, rect) {
        history.visible_targets().for_each(visit);
    }
    Some(())
}

pub(crate) fn dismiss_on_press(
    host: &mut (impl NavigationHost + ?Sized),
    rect: Option<Rect>,
    point: Point2D,
) {
    let state = host.navigation_state();
    if state.editor_ui.pinned_chat_header.focus.is_some()
        && !rect
            .is_some_and(|r| super::hit(&AIChatPlaceholder::from_editor(state), r, point).is_some())
    {
        state.editor_ui.pinned_chat_header.focus = None;
        host.navigation_invalidate();
    }
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    rect: Rect,
    key: &str,
    (modifier, shift, alt): (bool, bool, bool),
    now: u64,
) -> Option<bool> {
    if modifier || alt || !matches!(key, "Tab" | "Enter" | " " | "Escape") {
        return None;
    }
    let input_active = host.navigation_input_active();
    let state = host.navigation_state();
    if !available(state, now) || (input_active && !state.chat.focused) {
        return None;
    }
    let current = state
        .editor_ui
        .pinned_chat_header
        .focus
        .filter(|_| !state.chat.focused);
    let mut order = Vec::new();
    let panel = AIChatPlaceholder::from_editor(state);
    target_at(&panel, rect, |target| order.push(target.control))?;
    let current = current.filter(|control| order.contains(control));
    let from_draft = state.chat.focused;
    use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
    let chrome = state.editor_ui.editor_chrome_motion.keyboard_focus;
    let from_tab = matches!(
        chrome,
        Some(
            ChromeControl::WorkspaceTab(op_editor_core::LeftPanelTab::Chat)
                | ChromeControl::ChatHistory
        )
    );
    let step = match key {
        "Escape" if state.editor_ui.pinned_chat_header.expanded => {
            return Some(execute(host, Control::Expand))
        }
        "Escape" if state.editor_ui.pinned_chat_header.menu_open => Some(Control::Sessions),
        "Escape" if current.is_some() => {
            state.editor_ui.pinned_chat_header.dismiss();
            host.navigation_invalidate();
            return Some(true);
        }
        "Enter" | " " if !shift => return current.map(|control| execute(host, control)),
        "Tab" if shift && from_draft => order.last().copied(),
        "Tab" if !shift && from_tab => Some(Control::Sessions),
        "Tab" if current.is_some() => {
            let index = order.iter().position(|&control| Some(control) == current)?;
            let next = if shift {
                index.checked_sub(1)
            } else {
                Some(index + 1)
            };
            match next.and_then(|i| order.get(i)).copied() {
                Some(control) => Some(control),
                None => {
                    state.editor_ui.pinned_chat_header.dismiss();
                    if shift {
                        state.editor_ui.editor_chrome_motion.keyboard_focus = Some(
                            ChromeControl::WorkspaceTab(op_editor_core::LeftPanelTab::Chat),
                        );
                    } else {
                        // Return to the draft at its original caret, without sending.
                        state.chat.focused = true;
                        state.chat.input.touch(now);
                    }
                    host.navigation_invalidate();
                    return Some(true);
                }
            }
        }
        _ => return None,
    }?;
    if key == "Escape" {
        state.editor_ui.pinned_chat_header.menu_open = false;
    }
    focus(state, step, now);
    host.navigation_invalidate();
    Some(true)
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    panel: &AIChatPlaceholder<'_>,
    state: &EditorState,
    rect: Rect,
) {
    if !available(state, panel.now_ms) {
        return;
    }
    let Some((_, chat)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) else {
        return;
    };
    let mut nodes = Vec::new();
    let _ = target_at(panel, rect, |target| {
        let mut node = Node::new(Role::Button);
        let name = match target.control {
            Control::Sessions => {
                node.set_expanded(panel.pinned_header.menu_open);
                if panel.pinned_header.menu_open {
                    label(panel, "leftPanel.tab.chat").to_owned()
                } else {
                    format!("{} · {}", label(panel, "a11y.aiChat"), title(panel))
                }
            }
            Control::Expand => {
                node.set_expanded(panel.pinned_header.expanded);
                format!(
                    "{} · {}",
                    label(panel, expansion_key(panel)),
                    label(panel, "a11y.aiChat")
                )
            }
            Control::Switch(i) => format!(
                "{} · {}",
                label(panel, "a11y.aiChat"),
                panel.tabs_snapshot[i].title
            ),
            Control::Close(i) => format!(
                "{} · {}",
                label(panel, "common.close"),
                panel.tabs_snapshot[i].title
            ),
            Control::New => label(panel, "ai.newChat").to_owned(),
            Control::Previous => label(panel, "share.page.prev").to_owned(),
            Control::Next => label(panel, "share.page.next").to_owned(),
        };
        node.set_label(name);
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        let r = target.rect;
        let end = r.origin + r.size;
        node.set_bounds(accesskit::Rect::new(
            r.origin.x.into(),
            r.origin.y.into(),
            end.x.into(),
            end.y.into(),
        ));
        nodes.push((node_id(target.control), node));
    });
    let children = nodes
        .iter()
        .map(|(id, _)| *id)
        .chain(chat.children().iter().copied())
        .collect::<Vec<_>>();
    chat.set_children(children);
    if let Some(id) = panel
        .pinned_header
        .focus
        .filter(|_| !state.chat.focused)
        .map(node_id)
    {
        if nodes.iter().any(|(candidate, _)| *candidate == id) {
            tree.focus = id;
        }
    }
    tree.nodes.extend(nodes);
}

pub(crate) fn host_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus_only: bool,
) -> Option<bool> {
    if !is_control(id) {
        if focus_only
            && host
                .navigation_state()
                .editor_ui
                .pinned_chat_header
                .focus
                .take()
                .is_some()
        {
            host.navigation_invalidate();
        }
        return None;
    }
    let (w, h, now) = host.navigation_metrics();
    let Some(rect) = host.navigation_composer(w, h) else {
        return Some(false);
    };
    let state = host.navigation_state();
    if !available(state, now) {
        return Some(false);
    }
    let mut control = None;
    let _ = target_at(
        &AIChatPlaceholder::from_editor_at(state, now),
        rect,
        |target| {
            if node_id(target.control).0 == id {
                control = Some(target.control);
            }
        },
    );
    let Some(control) = control else {
        return Some(false);
    };
    if !state.chat.focused && host.navigation_input_active() {
        host.navigation_blur();
    }
    if !focus_only {
        return Some(execute(host, control));
    }
    focus(host.navigation_state(), control, now);
    host.navigation_invalidate();
    Some(true)
}
