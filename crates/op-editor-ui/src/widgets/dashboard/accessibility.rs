use accesskit::{Action, Node, NodeId, Role, Toggled, TreeUpdate};
use op_editor_core::{
    editor_ui_state::dashboard::{DashboardTab as Tab, DashboardTarget as Target},
    EditorState,
};

use super::input::{activate, available, open};
use super::layout::{intersection, label, scale_rect, DashboardLayout};
use crate::Rect;

pub const DASHBOARD_TRIGGER_ID: u64 = 43_100;
pub const DASHBOARD_DIALOG_ID: u64 = 43_101;
const TABS: u64 = 43_102;
const CONTENT: u64 = 43_103;
const CONTROL: u64 = 43_110;
const RECENT: u64 = 43_150;

fn id(target: Target) -> u64 {
    CONTROL
        + match target {
            Target::Close => 0,
            Target::New => 1,
            Target::Open => 2,
            Target::Studio => 3,
            Target::Templates(None) => 4,
            Target::Templates(Some(_)) => match target {
                Target::Templates(Some(
                    op_editor_core::scene_template_catalog::TemplateScene::Web,
                )) => 5,
                Target::Templates(Some(
                    op_editor_core::scene_template_catalog::TemplateScene::App,
                )) => 6,
                _ => 7,
            },
            Target::Figma => 8,
            Target::Html => 9,
            Target::Image => 10,
            Target::Tab(tab) => 11 + tab as u64,
            Target::Grid => 14,
            Target::List => 15,
            Target::Recent(i) => return RECENT + i as u64,
        }
}

fn target(raw: u64, state: &EditorState) -> Option<Target> {
    use op_editor_core::scene_template_catalog::TemplateScene;
    let action = match raw.checked_sub(CONTROL)? {
        0 => Target::Close,
        1 => Target::New,
        2 => Target::Open,
        3 => Target::Studio,
        4 => Target::Templates(None),
        5 => Target::Templates(Some(TemplateScene::Web)),
        6 => Target::Templates(Some(TemplateScene::App)),
        7 => Target::Templates(Some(TemplateScene::Slides)),
        8 => Target::Figma,
        9 => Target::Html,
        10 => Target::Image,
        11..=13 => Target::Tab(Tab::ALL[(raw - CONTROL - 11) as usize]),
        14 => Target::Grid,
        15 => Target::List,
        _ => {
            let i = usize::try_from(raw.checked_sub(RECENT)?).ok()?;
            let ui = &state.editor_ui;
            if ui.home.dashboard.tab != Tab::Recents || i >= ui.recent_files.len() {
                return None;
            }
            Target::Recent(i)
        }
    };
    Some(action)
}

fn node(role: Role, title: &str, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(title);
    node.set_bounds(accesskit::Rect {
        x0: rect.origin.x.into(),
        y0: rect.origin.y.into(),
        x1: (rect.origin.x + rect.size.x).into(),
        y1: (rect.origin.y + rect.size.y).into(),
    });
    if matches!(role, Role::Button | Role::Tab) {
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
    }
    node
}

pub(crate) fn extend_accessibility(
    tree: &mut TreeUpdate,
    state: &EditorState,
    trigger: Rect,
    w: f32,
    h: f32,
    now_ms: u64,
) {
    let ui = &state.editor_ui;
    if !available(state) {
        return;
    }
    let dashboard = &ui.home.dashboard;
    let sample = dashboard.motion(now_ms, ui.reduced_motion);
    let trigger_id = NodeId(DASHBOARD_TRIGGER_ID);
    let mut button = node(Role::Button, "Dashboard", trigger);
    button.set_expanded(sample.is_some());
    if let Some(sample) = sample {
        let layout = DashboardLayout::new(state, w, h);
        let pivot = layout.panel.origin + layout.panel.size * 0.5;
        let scaled = |r| scale_rect(r, pivot, sample.scale);
        let dialog_id = NodeId(DASHBOARD_DIALOG_ID);
        tree.nodes.truncate(1);
        tree.nodes[0].1.set_children(vec![trigger_id, dialog_id]);
        let mut dialog = node(Role::Dialog, "Dashboard", scaled(layout.panel));
        dialog.set_modal();
        let mut direct = Vec::new();
        let mut tablist = node(Role::TabList, "Files", scaled(layout.body));
        let mut tabpanel = node(
            Role::TabPanel,
            label(Target::Tab(dashboard.tab)),
            scaled(layout.body),
        );
        let mut tab_ids = Vec::new();
        let mut file_ids = Vec::new();
        if dashboard.interactive() {
            for control in layout.controls {
                let c = control.target;
                let visible = if control.pinned {
                    Some(control.rect)
                } else {
                    intersection(layout.body, control.rect)
                };
                let Some(visible) = visible else { continue };
                let id = NodeId(id(c));
                let bounds = scaled(visible);
                let n = match c {
                    Target::Tab(tab) => {
                        tab_ids.push(id);
                        let mut n = node(Role::Tab, label(c), bounds);
                        n.set_selected(tab == dashboard.tab);
                        n
                    }
                    Target::Recent(i) => {
                        file_ids.push(id);
                        node(Role::Button, ui.recent_files[i].file_name(), bounds)
                    }
                    Target::Grid | Target::List => {
                        file_ids.push(id);
                        let mut n = node(Role::Button, label(c), bounds);
                        n.set_toggled(if dashboard.list == (c == Target::List) {
                            Toggled::True
                        } else {
                            Toggled::False
                        });
                        n
                    }
                    _ => {
                        direct.push(id);
                        node(Role::Button, label(c), bounds)
                    }
                };
                tree.nodes.push((id, n));
            }
        }
        tablist.set_children(tab_ids);
        tabpanel.set_children(file_ids);
        direct.extend([NodeId(TABS), NodeId(CONTENT)]);
        dialog.set_children(direct);
        tree.nodes.extend([
            (dialog_id, dialog),
            (NodeId(TABS), tablist),
            (NodeId(CONTENT), tabpanel),
        ]);
        tree.focus = dashboard
            .focus
            .map(id)
            .map(NodeId)
            .filter(|focus| tree.nodes.iter().any(|(id, _)| id == focus))
            .unwrap_or(trigger_id);
    } else {
        let mut children = tree.nodes[0].1.children().to_vec();
        children.insert(1.min(children.len()), trigger_id);
        tree.nodes[0].1.set_children(children);
        if dashboard.return_to_trigger {
            tree.focus = trigger_id;
        }
    }
    tree.nodes.push((trigger_id, button));
}

pub(crate) fn accessibility_action(
    state: &mut EditorState,
    raw: u64,
    focus: bool,
    now_ms: u64,
) -> Option<bool> {
    if !available(state) {
        return None;
    }
    let ui = &mut state.editor_ui;
    let dashboard = &mut ui.home.dashboard;
    if raw == DASHBOARD_TRIGGER_ID {
        if focus {
            if dashboard.interactive() {
                // The opening trigger intentionally remains a valid focus
                // target. Do not restart the modal or its transition here.
                let changed = dashboard.focus.take().is_some();
                return Some(changed);
            }
            let changed = !dashboard.return_to_trigger;
            dashboard.return_to_trigger = true;
            return Some(changed);
        }
        if dashboard.motion(now_ms, ui.reduced_motion).is_some() {
            dashboard.close(now_ms, ui.reduced_motion);
            return Some(true);
        }
        return Some(open(state, now_ms));
    }
    if !dashboard.interactive() {
        if focus {
            dashboard.return_to_trigger = false;
        }
        return None;
    }
    let target = target(raw, state)?;
    if focus {
        let dashboard = &mut state.editor_ui.home.dashboard;
        let changed = dashboard.focus != Some(target);
        dashboard.focus = Some(target);
        Some(changed)
    } else {
        Some(activate(state, target, now_ms))
    }
}
