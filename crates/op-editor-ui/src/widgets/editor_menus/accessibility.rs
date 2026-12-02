//! Semantic rows, popup controls and the exact return target of a menu.

use accesskit::{Action, Node, NodeId, Role, Toggled, TreeUpdate};
use op_editor_core::editor_ui_state::editor_menus::{CopyAsFormat, MenuFocus, MenuKind};
use op_editor_core::{EditorState, Tool, ToolbarAction};

use super::{
    activate_rail, context_settings, higher_surface, layer_copy_as, layer_open, layer_tools,
    move_tools, shape_open, Effect,
};
use crate::widgets::layer_context_menu::{layer_tool_label, LayerContextAction, LayerContextMenu};
use crate::widgets::layer_panel_metrics::layer_action_targets;
use crate::widgets::layer_panel_walkers::visible_row_range;
use crate::widgets::{
    host_canvas_geometry as canvas, host_overlay_geometry, slides_panel_flow, LayerItem,
    LayerPanel, ShapeChoice, ShapePicker, Toolbar, ToolbarHit,
};
use crate::Rect;

pub const PRIMITIVES_TRIGGER_ID: u64 = 71_000;
pub const PRIMITIVES_MENU_ID: u64 = 71_001;
pub const MAIN_SHAPE_ID: u64 = 71_002;
pub const LAYER_MENU_ID: u64 = 71_003;
pub const MOVE_TOOLS_TRIGGER_ID: u64 = 71_011;
const MOVE_TOOLS_MENU_ID: u64 = 71_012;
const MOVE_TOOL_ITEM: u64 = 71_013;

/// The browser mirror takes focus for the same hosted rail roots it paints.
pub fn is_rail_menu_root(id: u64) -> bool {
    matches!(id, MOVE_TOOLS_MENU_ID | PRIMITIVES_MENU_ID | LAYER_MENU_ID)
}

const RAIL_CONTROLS: [(MenuFocus, u64); 12] = [
    (MenuFocus::MoveTools, MOVE_TOOLS_TRIGGER_ID),
    (MenuFocus::Primitives, PRIMITIVES_TRIGGER_ID),
    (MenuFocus::MainShape, MAIN_SHAPE_ID),
    (MenuFocus::RailTool(Tool::Select), 71_004),
    (MenuFocus::RailTool(Tool::Pen), 71_005),
    (MenuFocus::RailTool(Tool::Text), 71_006),
    (MenuFocus::RailTool(Tool::Frame), 71_007),
    (MenuFocus::RailTool(Tool::Note), 71_017),
    (MenuFocus::RailTool(Tool::Browser), 71_016),
    (MenuFocus::RailTool(Tool::Hand), 71_008),
    (MenuFocus::RailAction(ToolbarAction::ToggleComments), 71_009),
    (
        MenuFocus::RailAction(ToolbarAction::ToggleVariablesPanel),
        71_010,
    ),
];
const PRIMITIVES_ITEM: u64 = 71_100;
const LAYER_ITEM: u64 = 71_200;
const SETTINGS_OPENER: u64 = 71_256;
const LAYER_ADD_FLEX: u64 = 71_257;
const LAYER_COPY: u64 = 71_258;
const LAYER_PASTE: u64 = 71_259;
const LAYER_STACK_FRONT: u64 = 71_260;
const LAYER_STACK_BACK: u64 = 71_261;
const LAYER_PASTE_REPLACE: u64 = 71_262;
const LAYER_TOOLS: u64 = 71_263;
const LAYER_FLIP_X: u64 = 71_264;
const LAYER_FLIP_Y: u64 = 71_265;
const LAYER_FRAME: u64 = 71_266;
const CANVAS_PASTE_HERE: u64 = 71_269;
const COPY_MENU: u64 = 71_270;
const COPY_SVG: u64 = 71_271;
const COPY_PNG: u64 = 71_272;
const COPY_HTML: u64 = 71_273;
const COPY_JSON: u64 = 71_274;
const COPY_TAILWIND: u64 = 71_275;
const TOOLS_MENU: u64 = 71_280;
const TOOL_ITEM: u64 = 71_281;
const SETTINGS_MENU: u64 = 71_290;
const SETTINGS_ITEM: u64 = 71_291;

fn rail_control_id(focus: &MenuFocus) -> Option<u64> {
    RAIL_CONTROLS
        .iter()
        .find_map(|(candidate, id)| (candidate == focus).then_some(*id))
}

fn copy_item_id(format: CopyAsFormat) -> NodeId {
    NodeId(match format {
        CopyAsFormat::Html => COPY_HTML,
        CopyAsFormat::Tailwind => COPY_TAILWIND,
        CopyAsFormat::Json => COPY_JSON,
        CopyAsFormat::Png => COPY_PNG,
        CopyAsFormat::Svg => COPY_SVG,
    })
}

fn row_id(id: &op_editor_core::NodeId, eye: bool) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    id.as_str().hash(&mut hasher);
    // Both variants fit in an exact JavaScript integer. The low bit is
    // reserved for the eye, so it cannot collide with its owning row.
    (1 << 51) | ((hasher.finish() & ((1 << 50) - 1)) << 1) | u64::from(eye)
}

fn layer_items(
    menu: &LayerContextMenu,
) -> impl Iterator<Item = (usize, NodeId, LayerContextAction, &'static str, bool)> + '_ {
    menu.rows()
        .enumerate()
        .map(|(index, (action, label, enabled))| {
            let id = match action {
                LayerContextAction::Copy => LAYER_COPY,
                LayerContextAction::Paste => LAYER_PASTE,
                LayerContextAction::PasteHere => CANVAS_PASTE_HERE,
                LayerContextAction::PasteToReplace => LAYER_PASTE_REPLACE,
                LayerContextAction::BringToFront => LAYER_STACK_FRONT,
                LayerContextAction::SendToBack => LAYER_STACK_BACK,
                // The IDs track operations, not newly grouped row positions.
                LayerContextAction::CopyAs => 71_201,
                LayerContextAction::GroupSelection => 71_205,
                LayerContextAction::FrameSelection => LAYER_FRAME,
                LayerContextAction::AddFlexLayout => LAYER_ADD_FLEX,
                LayerContextAction::DistributeHorizontal => 71_267,
                LayerContextAction::DistributeVertical => 71_268,
                LayerContextAction::CreateComponent
                | LayerContextAction::DetachComponent
                | LayerContextAction::DetachInstance => 71_206,
                LayerContextAction::Delete => 71_209,
                LayerContextAction::BooleanUnion => 71_230,
                LayerContextAction::BooleanSubtract => 71_231,
                LayerContextAction::BooleanIntersect => 71_232,
                LayerContextAction::BooleanExclude => 71_233,
                LayerContextAction::LayerTools => LAYER_TOOLS,
                LayerContextAction::Settings => SETTINGS_OPENER,
                LayerContextAction::FlipHorizontal => LAYER_FLIP_X,
                LayerContextAction::FlipVertical => LAYER_FLIP_Y,
                _ => unreachable!("only professional Layers rows are registered here"),
            };
            (index, NodeId(id), action, label, enabled)
        })
}

fn add_children(tree: &mut TreeUpdate, parent: u64, children: Vec<(NodeId, Node)>) {
    if let Some((_, node)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == parent) {
        let mut existing = node.children().to_vec();
        existing.extend(children.iter().map(|(id, _)| *id));
        node.set_children(existing);
        tree.nodes.extend(children);
    }
}

fn node(role: Role, label: impl Into<String>, bounds: Rect, enabled: bool) -> Node {
    let mut node = Node::new(role);
    node.set_label(label.into());
    node.set_bounds(accesskit::Rect::new(
        bounds.origin.x.into(),
        bounds.origin.y.into(),
        (bounds.origin.x + bounds.size.x).into(),
        (bounds.origin.y + bounds.size.y).into(),
    ));
    if enabled {
        node.add_action(Action::Focus);
        if role != Role::Menu {
            node.add_action(Action::Click);
        }
    } else {
        node.set_disabled();
    }
    node
}

fn layer_area(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    let ui = &state.editor_ui;
    (ui.sidebar_open && slides_panel_flow::layers_tab_active(state)).then(|| {
        slides_panel_flow::layers_content_rect(state, canvas::layer_panel_rect_at(state, w, h))
    })
}

fn visible_layers(
    panel: &LayerPanel,
    rect: Rect,
) -> impl Iterator<Item = (&LayerItem, Rect, Rect)> {
    let region = panel.regions(rect);
    let row_height = panel.metrics.layer_row_height;
    visible_row_range(
        panel.items.len(),
        region.layers.offset,
        region.layers_view_h,
        row_height,
    )
    .filter_map(move |index| {
        let y = region.layers_rows_top - region.layers.offset + row_height * index as f32;
        let row = panel.inner_layer_row(rect, y);
        let clip = |rect: Rect| {
            let top = rect.origin.y.max(region.layers_rows_top);
            let bottom =
                (rect.origin.y + rect.size.y).min(region.layers_rows_top + region.layers_view_h);
            (bottom > top).then(|| Rect::xywh(rect.origin.x, top, rect.size.x, bottom - top))
        };
        let (eye, _) = layer_action_targets(row, panel.metrics);
        let bounds = clip(row)?;
        Some((
            &panel.items[index],
            bounds,
            clip(eye).unwrap_or(Rect::xywh(eye.origin.x, bounds.origin.y, eye.size.x, 0.0)),
        ))
    })
}

pub fn return_target_contains(
    state: &EditorState,
    panel: &LayerPanel,
    size: (f32, f32),
    point: crate::Point2D,
) -> bool {
    let (w, h) = size;
    let Some(focus) = state.editor_ui.editor_menus.returned_focus.as_ref() else {
        return false;
    };
    if let MenuFocus::LayerRow(id) | MenuFocus::Eye(id) = focus {
        let on_eye = matches!(focus, MenuFocus::Eye(_));
        return layer_area(state, w, h).is_some_and(|rect| {
            visible_layers(panel, rect).any(|(item, row, eye)| {
                &item.node_id == id
                    && !item.renaming
                    && (if on_eye { eye } else { row }).contains(point)
            })
        });
    }
    let rail = canvas::toolbar_rect_for(state, w, h);
    Toolbar::for_editor(state)
        .hit_test(rail, point)
        .and_then(Toolbar::menu_focus)
        .as_ref()
        == Some(focus)
}

fn tr(state: &EditorState, key: &'static str) -> &'static str {
    super::super::editor_state_ext::translate(&state.editor_ui, key)
}

pub fn extend_accessibility(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &LayerPanel,
    toolbar: Option<Rect>,
    size: (f32, f32),
    now: u64,
) {
    let ui = &state.editor_ui;
    if ui.touch_chrome() || ui.home.visible || ui.preview.mode {
        return;
    }
    let (w, h) = size;
    if let Some((rect, (_, root))) = toolbar.zip(
        tree.nodes
            .iter_mut()
            .find(|(id, _)| id.0 == crate::accessibility_regions::TOOLBAR_WIDGET_ID),
    ) {
        let bar = Toolbar::for_editor(state);
        let slots: Vec<_> = bar
            .menu_controls(rect)
            .filter_map(|(focus, hit, bounds)| {
                let id = rail_control_id(&focus)?;
                let (label, shortcut) = bar.label(hit)?;
                let mut control = node(Role::Button, label, bounds, true);
                if let Some(shortcut) = shortcut {
                    control.set_keyboard_shortcut(shortcut);
                }
                if hit == ToolbarHit::ToggleMoveTools {
                    control.set_expanded(move_tools::open(state));
                    if move_tools::open(state) {
                        control.push_controlled(NodeId(MOVE_TOOLS_MENU_ID));
                    }
                } else if hit == ToolbarHit::ToggleShapePicker {
                    control.set_expanded(shape_open(state));
                    if shape_open(state) {
                        control.push_controlled(NodeId(PRIMITIVES_MENU_ID));
                    }
                } else {
                    control.set_toggled(if bar.active_slot(hit) {
                        Toggled::True
                    } else {
                        Toggled::False
                    });
                }
                Some((NodeId(id), control))
            })
            .collect();
        // The navigation nodes are already registered. Place the tool and
        // toggle slots before them, in the visible order of the shared rail.
        let children: Vec<_> = slots
            .iter()
            .map(|(id, _)| *id)
            .chain(root.children().iter().copied())
            .collect();
        root.set_children(children);
        tree.nodes.extend(slots);
    }
    if let Some(rect) =
        layer_area(state, w, h).filter(|_| tree.nodes.iter().any(|(id, _)| id.0 == panel.id.0))
    {
        let mut rows = Vec::new();
        for (item, row, eye) in visible_layers(panel, rect) {
            let mut layer = node(Role::TreeItem, &item.label, row, true);
            layer.set_selected(state.is_selected(&item.node_id));
            layer.set_level(item.depth + 1);
            if item.has_children {
                layer.set_expanded(!item.collapsed);
            }
            if !item.renaming {
                let eye_id = NodeId(row_id(&item.node_id, true));
                let mut control = node(
                    Role::Button,
                    format!(
                        "{} · {}",
                        item.label,
                        tr(state, "layerMenu.toggleVisibility")
                    ),
                    eye,
                    true,
                );
                control.set_toggled(if item.hidden {
                    Toggled::False
                } else {
                    Toggled::True
                });
                layer.set_children(vec![eye_id]);
                tree.nodes.push((eye_id, control));
            }
            rows.push((NodeId(row_id(&item.node_id, false)), layer));
        }
        add_children(tree, panel.id.0, rows);
    }
    if higher_surface(state, now) {
        return;
    }
    let Some(window) = tree.tree.as_ref().map(|tree| tree.root) else {
        return;
    };
    if layer_open(state) {
        let Some(menu) = ui.layer_context_menu.clone() else {
            return;
        };
        let menu = LayerContextMenu::for_state_at(state, menu, Some(now));
        let frame = menu.frame();
        let child = layer_copy_as::CopyAsPopup::resolve(state, &menu, size, now);
        let copy = &ui.editor_menus.copy_as;
        let tools_child = layer_tools::resolve(state, &menu, size, now);
        let tools = &ui.editor_menus.layer_tools;
        let settings_child = context_settings::resolve(state, &menu, size, now);
        let settings = &ui.editor_menus.context_settings;
        let rows = layer_items(&menu)
            .map(|(index, id, action, label, enabled)| {
                let mut item = node(
                    Role::MenuItem,
                    label,
                    frame.project(menu.row_rect(index)),
                    enabled,
                );
                if action == LayerContextAction::CopyAs {
                    item.set_expanded(copy.open && child.is_some());
                    if child.is_some() {
                        item.push_controlled(NodeId(COPY_MENU));
                    }
                }
                if action == LayerContextAction::LayerTools {
                    item.set_expanded(tools.open && tools_child.is_some());
                    if tools_child.is_some() {
                        item.push_controlled(NodeId(TOOLS_MENU));
                    }
                }
                if action == LayerContextAction::Settings {
                    item.set_has_popup(accesskit::HasPopup::Menu);
                    item.set_expanded(settings.open && settings_child.is_some());
                    if settings_child.is_some() {
                        item.push_controlled(NodeId(SETTINGS_MENU));
                    }
                }
                if let Some((_, keys)) = action.shortcut().filter(|_| enabled) {
                    item.set_keyboard_shortcut(keys);
                }
                (id, item)
            })
            .collect();
        add_menu(
            tree,
            window.0,
            LAYER_MENU_ID,
            tr(
                state,
                if menu.state.target == op_editor_core::LayerContextTarget::Canvas {
                    "preview.device.canvas"
                } else {
                    "a11y.layerContextMenu"
                },
            ),
            menu.painted_rect(),
            rows,
            ui.editor_menus
                .row_focus
                .and_then(|index| layer_items(&menu).nth(index).map(|(_, id, _, _, _)| id)),
        );
        if let Some(child) = child {
            let parent_focus = tree.focus;
            let rows = child
                .items()
                .map(|(format, bounds)| {
                    (
                        copy_item_id(format),
                        node(
                            Role::MenuItem,
                            tr(state, layer_copy_as::label_key(format)),
                            bounds,
                            copy.open && layer_copy_as::effect(state, format).is_some(),
                        ),
                    )
                })
                .collect();
            add_menu(
                tree,
                window.0,
                COPY_MENU,
                tr(state, "layerMenu.copyAs"),
                child.bounds(),
                rows,
                copy.item_focused.map(copy_item_id),
            );
            if !copy.open || copy.item_focused.is_none() || tree.focus == NodeId(COPY_MENU) {
                tree.focus = parent_focus;
            }
        }
        if let Some(child) = tools_child {
            let parent_focus = tree.focus;
            let rows = layer_tools::ACTIONS
                .into_iter()
                .enumerate()
                .map(|(i, action)| {
                    (
                        NodeId(TOOL_ITEM + i as u64),
                        node(
                            Role::MenuItem,
                            layer_tool_label(action, ui.effective_locale()),
                            child.frame.project(child.row(i)),
                            tools.open && layer_tools::effect(state, i).is_some(),
                        ),
                    )
                })
                .collect();
            add_menu(
                tree,
                window.0,
                TOOLS_MENU,
                tr(state, layer_tools::LABEL),
                child.bounds(),
                rows,
                tools.item_focused.map(|i| NodeId(TOOL_ITEM + i as u64)),
            );
            if !tools.open || tools.item_focused.is_none() || tree.focus == NodeId(TOOLS_MENU) {
                tree.focus = parent_focus;
            }
        }
        if let Some(child) = settings_child {
            let parent_focus = tree.focus;
            let rows = (0..context_settings::COUNT)
                .map(|index| {
                    let checked = context_settings::checked(state, index);
                    let role = if checked.is_some() {
                        Role::MenuItemCheckBox
                    } else {
                        Role::MenuItem
                    };
                    let mut item = node(
                        role,
                        tr(state, context_settings::label(index)),
                        child.frame.project(child.row(index)),
                        settings.open,
                    );
                    if let Some(on) = checked {
                        item.set_toggled(if on { Toggled::True } else { Toggled::False });
                    }
                    (NodeId(SETTINGS_ITEM + index as u64), item)
                })
                .collect();
            add_menu(
                tree,
                window.0,
                SETTINGS_MENU,
                tr(state, context_settings::LABEL),
                child.bounds(),
                rows,
                settings
                    .item_focused
                    .map(|i| NodeId(SETTINGS_ITEM + i as u64)),
            );
            if !settings.open || settings.item_focused.is_none() {
                tree.focus = parent_focus;
            }
        }
    } else if shape_open(state) && toolbar.is_some() {
        let frame = host_overlay_geometry::shape_picker_frame(state, w, h, now);
        let picker = ShapePicker::for_editor_ui(ui);
        let rows = picker
            .rows()
            .enumerate()
            .filter(|(index, _)| picker.visible_indices().contains(index))
            .map(|(index, (choice, label))| {
                let mut item = node(
                    Role::MenuItem,
                    label,
                    frame.project(picker.row_rect(frame.rect, index)),
                    true,
                );
                if let ShapeChoice::Tool(tool) = choice {
                    item.set_selected(tool == ui.shape_tool);
                }
                (NodeId(PRIMITIVES_ITEM + index as u64), item)
            })
            .collect();
        add_menu(
            tree,
            window.0,
            PRIMITIVES_MENU_ID,
            tr(state, "editorRail.primitives"),
            frame.project(frame.rect),
            rows,
            ui.editor_menus
                .row_focus
                .map(|index| NodeId(PRIMITIVES_ITEM + index as u64)),
        );
    } else if move_tools::open(state) && toolbar.is_some() {
        let frame = move_tools::frame(state, size, now);
        let bar = Toolbar::for_editor(state);
        let selected = ui.editor_menus.selection_tool(state.tool);
        let rows = move_tools::TOOLS
            .into_iter()
            .enumerate()
            .filter_map(|(i, tool)| {
                let (label, shortcut) = bar.label(ToolbarHit::Tool(tool))?;
                let mut item = node(
                    Role::MenuItemRadio,
                    label,
                    frame.project(move_tools::row(frame.rect, i)),
                    true,
                );
                if let Some(shortcut) = shortcut {
                    item.set_keyboard_shortcut(shortcut);
                }
                item.set_toggled(if tool == selected {
                    Toggled::True
                } else {
                    Toggled::False
                });
                Some((NodeId(MOVE_TOOL_ITEM + i as u64), item))
            })
            .collect();
        add_menu(
            tree,
            window.0,
            MOVE_TOOLS_MENU_ID,
            move_tools::label(state),
            frame.project(frame.rect),
            rows,
            ui.editor_menus
                .row_focus
                .map(|i| NodeId(MOVE_TOOL_ITEM + i as u64)),
        );
    } else if let Some(target) = &ui.editor_menus.returned_focus {
        let id = match target {
            MenuFocus::LayerRow(id) => Some(row_id(id, false)),
            MenuFocus::Eye(id) => Some(row_id(id, true)),
            MenuFocus::Canvas => Some(crate::accessibility_regions::CANVAS_WIDGET_ID),
            _ => rail_control_id(target),
        }
        .map(NodeId);
        if let Some(id) = id.filter(|id| tree.nodes.iter().any(|(node, _)| node == id)) {
            tree.focus = id;
        }
    }
}

fn add_menu(
    tree: &mut TreeUpdate,
    parent: u64,
    id: u64,
    label: &str,
    bounds: Rect,
    rows: Vec<(NodeId, Node)>,
    row_focus: Option<NodeId>,
) {
    let target = row_focus
        .and_then(|target| rows.iter().find(|(id, _)| *id == target))
        .filter(|(_, node)| !node.is_disabled());
    tree.focus = target.map_or(NodeId(id), |(id, _)| *id);
    add_children(
        tree,
        parent,
        vec![(NodeId(id), node(Role::Menu, label, bounds, true))],
    );
    add_children(tree, id, rows);
}

pub fn action(
    state: &mut EditorState,
    panel: &LayerPanel,
    size: (f32, f32),
    id: u64,
    focus: bool,
    now: u64,
) -> Option<Effect> {
    if higher_surface(state, now) || state.editor_ui.touch_chrome() {
        return None;
    }
    let (w, h) = size;
    if layer_open(state) {
        if (SETTINGS_ITEM..SETTINGS_ITEM + context_settings::COUNT as u64).contains(&id) {
            let index = (id - SETTINGS_ITEM) as usize;
            let menus = &mut state.editor_ui.editor_menus;
            if !menus.context_settings.open || menus.closing(MenuKind::Layer) {
                return Some(Effect::Handled);
            }
            if focus {
                menus.context_settings.item_focused = Some(index);
                return Some(Effect::Handled);
            }
            return Some(context_settings::activate(state, index));
        }
        if (TOOL_ITEM..TOOL_ITEM + layer_tools::ACTIONS.len() as u64).contains(&id) {
            let menus = &state.editor_ui.editor_menus;
            if !menus.layer_tools.open || menus.closing(MenuKind::Layer) {
                return Some(Effect::Handled);
            }
            let index = (id - TOOL_ITEM) as usize;
            let effect = layer_tools::effect(state, index);
            if focus {
                if effect.is_some() {
                    state.editor_ui.editor_menus.layer_tools.item_focused = Some(index);
                }
                return Some(Effect::Handled);
            }
            return effect.or(Some(Effect::Handled));
        }
        if let Some(format) = match id {
            COPY_HTML => Some(CopyAsFormat::Html),
            COPY_TAILWIND => Some(CopyAsFormat::Tailwind),
            COPY_JSON => Some(CopyAsFormat::Json),
            COPY_SVG => Some(CopyAsFormat::Svg),
            COPY_PNG => Some(CopyAsFormat::Png),
            _ => None,
        } {
            let menus = &state.editor_ui.editor_menus;
            if !menus.copy_as.open || menus.closing(MenuKind::Layer) {
                return Some(Effect::Handled);
            }
            let effect = layer_copy_as::effect(state, format);
            if focus {
                if effect.is_some() {
                    state.editor_ui.editor_menus.copy_as.item_focused = Some(format);
                }
                return Some(Effect::Handled);
            }
            return effect.or(Some(Effect::Handled));
        }
        if !(LAYER_ITEM..=LAYER_FRAME).contains(&id) && id != CANVAS_PASTE_HERE {
            return None;
        }
        let ui = &state.editor_ui;
        if ui.editor_menus.closing(MenuKind::Layer) {
            return Some(Effect::Handled);
        }
        let menu = ui.layer_context_menu.clone()?;
        let panel = LayerContextMenu::for_state(state, menu.clone());
        let (index, _, action, _, enabled) =
            layer_items(&panel).find(|(_, item, _, _, _)| item.0 == id)?;
        if !enabled {
            return Some(Effect::Handled);
        }
        if !focus {
            if action == LayerContextAction::CopyAs {
                layer_copy_as::open(state, index, true, now);
                return Some(Effect::Handled);
            }
            if action == LayerContextAction::LayerTools {
                layer_tools::open(state, index, true, now);
                return Some(Effect::Handled);
            }
            if action == LayerContextAction::Settings {
                context_settings::open(state, index, true, now);
                return Some(Effect::Handled);
            }
            return Some(Effect::Layer(action, menu.target));
        }
        let ui = &mut state.editor_ui;
        if action != LayerContextAction::CopyAs {
            ui.editor_menus.copy_as.close(now, ui.reduced_motion);
        }
        if action != LayerContextAction::LayerTools {
            ui.editor_menus.layer_tools.close(now, ui.reduced_motion);
        }
        if action != LayerContextAction::Settings {
            ui.editor_menus
                .context_settings
                .close(now, ui.reduced_motion);
        }
        ui.editor_menus.row_focus = Some(index);
        return Some(Effect::Handled);
    }
    if shape_open(state) {
        if !(PRIMITIVES_ITEM..LAYER_ITEM).contains(&id) {
            return None;
        }
        let ui = &state.editor_ui;
        if ui.editor_menus.closing(MenuKind::Primitives) {
            return Some(Effect::Handled);
        }
        let index = (id - PRIMITIVES_ITEM) as usize;
        let picker = ShapePicker::for_editor_ui(ui);
        if !picker.visible_indices().contains(&index) {
            return Some(Effect::Handled);
        }
        let choice = picker.choice_at(index)?;
        if !focus {
            return Some(Effect::Shape(choice));
        }
        state.editor_ui.editor_menus.row_focus = Some(index);
        return Some(Effect::Handled);
    }
    if move_tools::open(state) {
        if id == MOVE_TOOLS_TRIGGER_ID && !focus {
            move_tools::toggle(state, now);
            return Some(Effect::Handled);
        }
        let index = id.checked_sub(MOVE_TOOL_ITEM)? as usize;
        let tool = *move_tools::TOOLS.get(index)?;
        if state.editor_ui.editor_menus.closing(MenuKind::MoveTools) {
            return Some(Effect::Handled);
        }
        if focus {
            state.editor_ui.editor_menus.row_focus = Some(index);
            return Some(Effect::Handled);
        }
        return Some(move_tools::choose(state, tool, now));
    }
    if let Some((target, _)) = RAIL_CONTROLS.iter().find(|(_, node)| *node == id) {
        if !canvas::toolbar_fits(canvas::usable_canvas_rect(state, w, h).size.x) {
            return None;
        }
        if focus {
            state.editor_ui.editor_menus.returned_focus = Some(target.clone());
        } else {
            return activate_rail(state, target, now);
        }
        return Some(Effect::Handled);
    }
    if id >= 1 << 51 {
        let (item, _, _) = visible_layers(panel, layer_area(state, w, h)?)
            .find(|(item, _, _)| row_id(&item.node_id, id & 1 == 1) == id)?;
        if id & 1 == 1 && !item.renaming {
            if !focus {
                return Some(Effect::Eye(item.node_id.clone()));
            }
            state.editor_ui.editor_menus.returned_focus =
                Some(MenuFocus::Eye(item.node_id.clone()));
        } else if !focus {
            return Some(Effect::Select(item.node_id.clone()));
        } else if !item.renaming {
            state.editor_ui.editor_menus.returned_focus =
                Some(MenuFocus::LayerRow(item.node_id.clone()));
        }
        return Some(Effect::Handled);
    }
    if focus {
        state.editor_ui.editor_menus.returned_focus = None;
    }
    None
}
