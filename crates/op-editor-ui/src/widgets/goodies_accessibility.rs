//! Semantic nodes from the same Goodies geometry and actions used by paint.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{
    editor_ui_state::{AssetCenterFocus as Focus, AssetCenterTab, AssetShaderCategory},
    EditorState,
};

use super::{goodies_keyboard, goodies_shaders, SceneTemplatePanel};
use crate::accessibility_regions::{GOODIES_DIALOG_ID, GOODIES_TRIGGER_ID};
use crate::widgets::{host_overlay_geometry, press_flow, TopBarHit};
use crate::Rect;

const TABLIST: u64 = 42_102;
const PANEL: u64 = 42_103;
const CLOSE: u64 = 42_104;
const TAB: u64 = 42_110;
const CATEGORY: u64 = 42_120;
const ADD: u64 = 42_130;

fn id_of(focus: Focus) -> Option<NodeId> {
    Some(NodeId(match focus {
        Focus::Editor => return None,
        Focus::Trigger => GOODIES_TRIGGER_ID,
        Focus::Close => CLOSE,
        Focus::Tab(t) => TAB + t as u64,
        Focus::Category(c) => CATEGORY + c as u64,
        Focus::AddShader(i) => ADD + i as u64,
    }))
}

fn node(role: Role, label: impl Into<Box<str>>, bounds: Rect) -> Node {
    let mut n = Node::new(role);
    n.set_label(label);
    n.set_bounds(accesskit::Rect {
        x0: f64::from(bounds.origin.x),
        y0: f64::from(bounds.origin.y),
        x1: f64::from(bounds.origin.x + bounds.size.x),
        y1: f64::from(bounds.origin.y + bounds.size.y),
    });
    if matches!(role, Role::Button | Role::Tab) {
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
    }
    n
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    trigger: Rect,
    width: f32,
    height: f32,
) {
    let center = &state.editor_ui.scene_template_center;
    let trigger_visible = !state.editor_ui.touch_chrome() && trigger.size.x > 0.0;
    let trigger_id = NodeId(GOODIES_TRIGGER_ID);
    if let (Some(panel), Some(view)) = (
        host_overlay_geometry::scene_template_panel_rect(state, width, height),
        SceneTemplatePanel::for_editor(state),
    ) {
        tree.nodes.truncate(1);
        let dialog_id = NodeId(GOODIES_DIALOG_ID);
        let mut roots = Vec::new();
        if trigger_visible {
            roots.push(trigger_id);
        }
        roots.push(dialog_id);
        tree.nodes[0].1.set_children(roots);
        let mut dialog = node(Role::Dialog, "Goodies", panel);
        dialog.set_modal();
        dialog.set_children(vec![NodeId(TABLIST), NodeId(PANEL), NodeId(CLOSE)]);
        tree.nodes.push((dialog_id, dialog));

        let mut tabs = node(
            Role::TabList,
            "Asset categories",
            view.tab_track_rect(panel),
        );
        let mut body = node(
            Role::TabPanel,
            view.tab_label(view.tab()),
            view.cards_viewport(panel),
        );
        let mut tab_ids = Vec::new();
        let mut body_ids = Vec::new();
        let shader_action = (view.tab() == AssetCenterTab::Shaders)
            .then(|| goodies_shaders::action_for(state))
            .flatten();
        for (focus, bounds) in view.goodies_controls(panel) {
            let id = id_of(focus).expect("a gallery control has a fixed node id");
            let control = match focus {
                Focus::Tab(tab) => {
                    tab_ids.push(id);
                    let mut tab_node = node(Role::Tab, view.tab_label(tab), bounds);
                    tab_node.set_selected(tab == view.tab());
                    tab_node
                }
                Focus::Close => node(Role::Button, "Close Goodies", bounds),
                Focus::Category(category) => {
                    body_ids.push(id);
                    let mut control = node(
                        Role::Button,
                        goodies_shaders::category_label(category),
                        bounds,
                    );
                    control.set_toggled(if category == center.shader_category {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    });
                    control
                }
                Focus::AddShader(index) => {
                    let Some(action) = shader_action else {
                        continue;
                    };
                    if !goodies_shaders::intersects(bounds, view.shader_layout(panel).viewport) {
                        continue;
                    }
                    body_ids.push(id);
                    node(
                        Role::Button,
                        format!(
                            "{} · {}",
                            action.label(),
                            goodies_shaders::preset_name(index)
                        ),
                        bounds,
                    )
                }
                _ => continue,
            };
            tree.nodes.push((id, control));
        }
        tabs.set_children(tab_ids);
        body.set_children(body_ids);
        tree.nodes.push((NodeId(TABLIST), tabs));
        tree.nodes.push((NodeId(PANEL), body));
        tree.focus = id_of(center.chrome_focus)
            .filter(|id| {
                tree.nodes.iter().any(|(n, _)| id == n) || (*id == trigger_id && trigger_visible)
            })
            .unwrap_or(dialog_id);
    } else if trigger_visible {
        let mut children = tree.nodes[0].1.children().to_vec();
        children.insert(1.min(children.len()), trigger_id);
        tree.nodes[0].1.set_children(children);
        if center.chrome_focus == Focus::Trigger {
            tree.focus = trigger_id;
        }
    }
    if trigger_visible {
        let mut control = node(Role::Button, "Goodies", trigger);
        control.set_expanded(center.open);
        tree.nodes.push((trigger_id, control));
    }
}

pub(crate) fn action(
    state: &mut EditorState,
    raw: u64,
    focus: bool,
    viewport: (f32, f32),
    now_ms: u64,
) -> Option<bool> {
    let center = &state.editor_ui.scene_template_center;
    if raw == GOODIES_TRIGGER_ID {
        if focus {
            if center.chrome_focus == Focus::Trigger {
                return Some(false);
            }
            state.editor_ui.scene_template_center.chrome_focus = Focus::Trigger;
            state.chat.blur_input(now_ms);
        } else if center.open {
            state.editor_ui.close_scene_template_center();
        } else {
            press_flow::apply_shared_top_bar_hit(state, TopBarHit::OpenAssetCenter, now_ms);
        }
        return Some(true);
    }
    if !center.open {
        if focus && center.chrome_focus == Focus::Trigger {
            state.editor_ui.scene_template_center.chrome_focus = Focus::Editor;
        }
        return None;
    }
    let target = if raw == CLOSE {
        Focus::Close
    } else if let Some(tab) = AssetCenterTab::ALL
        .iter()
        .find(|&&tab| raw == TAB + tab as u64)
    {
        Focus::Tab(*tab)
    } else if center.tab == AssetCenterTab::Shaders {
        if let Some(category) = AssetShaderCategory::ALL
            .iter()
            .find(|&&c| raw == CATEGORY + c as u64)
        {
            Focus::Category(*category)
        } else {
            let index = raw.checked_sub(ADD)? as usize;
            if !goodies_shaders::preset_in_category(index, center.shader_category)
                || goodies_shaders::action_for(state).is_none()
            {
                return None;
            }
            Focus::AddShader(index)
        }
    } else {
        return None;
    };
    Some(if focus {
        crate::widgets::scene_template_press_flow::focus_gallery_control(state, target)
    } else {
        goodies_keyboard::activate(state, target, viewport, now_ms)
    })
}
