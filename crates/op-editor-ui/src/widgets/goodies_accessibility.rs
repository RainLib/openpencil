//! Semantic controls from the same Goodies geometry and actions as paint.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{
    editor_ui_state::{
        AssetCenterFocus as Focus, AssetCenterTab, ShaderCatalogAction, ShaderCatalogControl,
    },
    pen_shader_catalog, EditorState,
};

use super::goodies_catalog as catalog;
use super::{goodies_keyboard, SceneTemplatePanel};
use crate::accessibility_regions::{GOODIES_DIALOG_ID, GOODIES_TRIGGER_ID};
use crate::widgets::{host_overlay_geometry, press_flow, TopBarHit};
use crate::Rect;

const TABLIST: u64 = 42_102;
const PANEL: u64 = 42_103;
const CLOSE: u64 = 42_104;
const TAB: u64 = 42_110;
const CATALOG: u64 = 0x0012_0000_0000_0000;
const FAMILY: u64 = CATALOG + 0x1000;

fn id_of(focus: Focus) -> Option<NodeId> {
    Some(NodeId(match focus {
        Focus::Editor => return None,
        Focus::Trigger => GOODIES_TRIGGER_ID,
        Focus::Close => CLOSE,
        Focus::Tab(t) => TAB + t as u64,
        Focus::ShaderCatalog(c) => CATALOG + catalog::slot(c) as u64,
    }))
}

fn node(role: Role, label: impl Into<Box<str>>, bounds: Rect) -> Node {
    let mut n = Node::new(role);
    n.set_label(label);
    let end = bounds.origin + bounds.size;
    n.set_bounds(accesskit::Rect::new(
        f64::from(bounds.origin.x),
        f64::from(bounds.origin.y),
        f64::from(end.x),
        f64::from(end.y),
    ));
    if matches!(role, Role::Button | Role::Tab) {
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
    }
    n
}

fn append_catalogue(
    tree: &mut TreeUpdate,
    view: &SceneTemplatePanel<'_>,
    panel: Rect,
) -> Vec<NodeId> {
    let Some(families) = pen_shader_catalog::families() else {
        return Vec::new();
    };
    let layout = view.shader_layout(panel);
    let active = view.active_shader_tile();
    let mut groups = Vec::new();
    for i in layout.visible_families() {
        let Some(bounds) = layout.family(i).and_then(|f| layout.clipped(f.bounds)) else {
            continue;
        };
        let family = &families[i];
        let group_id = NodeId(FAMILY + i as u64);
        let mut group = node(Role::Group, family.family.as_str(), bounds);
        let mut children = Vec::new();
        for (j, tile) in family.tiles.iter().enumerate() {
            let entry = i * family.tiles.len() + j;
            let key = catalog::control(entry, None);
            let Some(bounds) = catalog::control_rect(layout, key).and_then(|r| layout.clipped(r))
            else {
                continue;
            };
            let name = format!("{} — {}", family.family, tile.variant);
            let revealed = active == Some(entry);
            let mut body = catalog_control(
                view.state,
                key,
                format!("Use shader example: {name}"),
                bounds,
            );
            body.set_expanded(revealed);
            push_control(tree, &mut children, key, body);
            if !revealed {
                continue;
            }
            for action in ShaderCatalogAction::ALL {
                let key = catalog::control(entry, Some(action));
                let Some(bounds) =
                    catalog::control_rect(layout, key).and_then(|r| layout.clipped(r))
                else {
                    continue;
                };
                let label = format!("{}: {name}", catalog::action_label(action));
                push_control(
                    tree,
                    &mut children,
                    key,
                    catalog_control(view.state, key, label, bounds),
                );
            }
        }
        group.set_children(children);
        groups.push(group_id);
        tree.nodes.push((group_id, group));
    }
    groups
}

fn catalog_control(
    state: &EditorState,
    key: ShaderCatalogControl,
    label: String,
    rect: Rect,
) -> Node {
    let mut n = node(Role::Button, label, rect);
    if !catalog::enabled(state, key) {
        n.set_disabled();
        n.remove_action(Action::Click);
        // The preview can still receive focus so a keyboard user can reach
        // its available actions without activating its disabled body.
        if key.button.is_some() {
            n.remove_action(Action::Focus);
        }
    }
    n
}

fn push_control(
    tree: &mut TreeUpdate,
    children: &mut Vec<NodeId>,
    key: ShaderCatalogControl,
    n: Node,
) {
    let id = NodeId(CATALOG + catalog::slot(key) as u64);
    children.push(id);
    tree.nodes.push((id, n));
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
        let mut tab_ids = Vec::new();
        for (rect, tab) in view.tab_chip_rects(panel) {
            let id = NodeId(TAB + tab as u64);
            let mut control = node(Role::Tab, view.tab_label(tab), rect);
            control.set_selected(tab == view.tab());
            tab_ids.push(id);
            tree.nodes.push((id, control));
        }
        tabs.set_children(tab_ids);
        tree.nodes.push((NodeId(TABLIST), tabs));

        let mut body = node(
            Role::TabPanel,
            view.tab_label(view.tab()),
            view.cards_viewport(panel),
        );
        if view.tab() == AssetCenterTab::Shaders {
            body.set_children(append_catalogue(tree, &view, panel));
        }
        tree.nodes.push((NodeId(PANEL), body));
        tree.nodes.push((
            NodeId(CLOSE),
            node(Role::Button, "Close Goodies", view.close_rect_for(panel)),
        ));
        tree.focus = id_of(center.chrome_focus)
            .filter(|id| {
                tree.nodes.iter().any(|(n, _)| id == n) || (*id == trigger_id && trigger_visible)
            })
            .unwrap_or(dialog_id);
    } else if trigger_visible {
        let mut children = tree.nodes[0].1.children().to_vec();
        children.insert(1.min(children.len()), trigger_id);
        tree.nodes[0].1.set_children(children);
        if center.chrome_focus == Focus::Trigger
            || state.editor_ui.editor_chrome_motion.keyboard_focus
                == Some(crate::workspace_accessibility::desktop_command_focus(
                    op_editor_core::TopBarButton::OpenAssetCenter,
                ))
        {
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
    let panel = host_overlay_geometry::scene_template_panel_rect(state, viewport.0, viewport.1)?;
    let target = if raw == CLOSE {
        Focus::Close
    } else if let Some(tab) = AssetCenterTab::ALL
        .iter()
        .find(|&&tab| raw == TAB + tab as u64)
    {
        Focus::Tab(*tab)
    } else if (CATALOG..FAMILY).contains(&raw) {
        let key = catalog::from_slot((raw - CATALOG) as usize);
        let view = SceneTemplatePanel::for_editor(state)?;
        let layout = view.shader_layout(panel);
        if view.tab() != AssetCenterTab::Shaders
            || catalog::control_rect(layout, key)
                .and_then(|r| layout.clipped(r))
                .is_none()
            || (key.button.is_some() && view.active_shader_tile() != Some(key.entry))
            || (!(focus && key.button.is_none()) && !catalog::enabled(state, key))
        {
            return Some(false);
        }
        Focus::ShaderCatalog(key)
    } else {
        return None;
    };
    Some(if focus {
        goodies_keyboard::set_focus(state, target, panel)
    } else {
        goodies_keyboard::activate(state, target, viewport, now_ms)
    })
}
