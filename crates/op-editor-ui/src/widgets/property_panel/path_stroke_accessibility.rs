//! Semantic controls for the inline Path Stroke paint and length inputs.

use super::{field_label, Button, PropertyPanel};
use crate::widgets::{
    editor_navigation_host::NavigationHost, host_canvas_geometry, property_panel_commit as commit,
    PropertyPanelAction as A,
};
use crate::Rect;
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{ColorTarget, EditorState, PropertyFocus as F};

const INPUT_START: u64 = 2041;
const EYE: u64 = 2047;
const REMOVE: u64 = 2048;
const ADD: u64 = 2049;
const SWATCH: u64 = 2060;
const PAINT_ROW: u64 = 0x0013_0000_0000_0000;
const FIELDS: [F; 6] = [
    F::StrokeHex,
    F::StrokeOpacity,
    F::StrokeWidth,
    F::StrokeDash,
    F::StrokeGap,
    F::StrokePattern,
];

pub fn text_focus(id: u64) -> bool {
    (INPUT_START..EYE).contains(&id) || paint_row_id(id) && id % 8 < 2
}

pub fn owns_focus(id: u64) -> bool {
    (INPUT_START..=ADD).contains(&id) || id == SWATCH || paint_row_id(id)
}

fn paint_row_id(id: u64) -> bool {
    id >> 48 == PAINT_ROW >> 48
}

fn paint_id(index: usize, control: u64) -> u64 {
    PAINT_ROW + index as u64 * 8 + control
}

fn field_id(field: F) -> Option<u64> {
    match field {
        F::StrokePaintHex(index) => Some(paint_id(index, 0)),
        F::StrokePaintOpacity(index) => Some(paint_id(index, 1)),
        _ => FIELDS
            .iter()
            .position(|&key| key == field)
            .map(|index| INPUT_START + index as u64),
    }
}

fn action_id(action: &A) -> Option<u64> {
    Some(match action {
        A::PathStroke(Button::ToggleVisibility) => EYE,
        A::PathStroke(Button::Remove) => REMOVE,
        A::PathStroke(Button::Add) => ADD,
        A::PathStroke(Button::TogglePaintVisibility(index)) => paint_id(*index, 2),
        A::PathStroke(Button::RemovePaint(index)) => paint_id(*index, 3),
        A::OpenColorPicker(ColorTarget::Stroke) => SWATCH,
        A::OpenColorPicker(ColorTarget::StrokePaint(index)) => paint_id(*index, 4),
        _ => return None,
    })
}

enum Target {
    Input(F),
    Action(A),
}

fn rows(panel: &PropertyPanel, physical: Rect) -> Vec<(u64, Target, Rect)> {
    let Some(profile) = &panel.path_stroke else {
        return Vec::new();
    };
    let logical = panel.logical_rect(physical);
    let visible = panel.visible_sections();
    let viewport = panel.scrolling_viewport(logical);
    let project = |rect: Rect| {
        super::super::mixed_stroke_edges::contains_rect(viewport, rect)
            .then(|| panel.physical_rect(logical, rect))
    };
    let mut rows = Vec::new();
    if let Some(layout) = super::Layout::for_panel(panel, panel.scrolled_rect(logical)) {
        rows.extend(
            layout
                .inputs(
                    visible.color_variable_count > 0 || visible.stroke_variable_bound,
                    visible.stroke_variable_bound,
                )
                .filter_map(|(field, rect)| {
                    Some((field_id(field)?, Target::Input(field), project(rect)?))
                }),
        );
    }
    if profile.layout.editable {
        rows.extend(
            panel
                .popup_action_rects(logical)
                .into_iter()
                .filter_map(|(action, rect)| {
                    Some((action_id(&action)?, Target::Action(action), project(rect)?))
                }),
        );
    }
    rows.sort_by(|(_, _, a), (_, _, b)| {
        a.origin
            .y
            .total_cmp(&b.origin.y)
            .then(a.origin.x.total_cmp(&b.origin.x))
    });
    rows
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &PropertyPanel,
    physical: Rect,
) {
    if !super::super::mixed_stroke_edges::available(state) {
        return;
    }
    let Some(profile) = &panel.path_stroke else {
        return;
    };
    let mut children = Vec::new();
    for (id, target, rect) in rows(panel, physical) {
        let label = |name| {
            if paint_row_id(id) {
                format!("{name} {}", (id - PAINT_ROW) / 8 + 1)
            } else {
                String::from(name)
            }
        };
        let mut node = match target {
            Target::Input(field) => {
                let mut node = Node::new(Role::TextInput);
                node.set_label(label(field_label(panel, field)));
                let active = profile.layout.editable && state.ui.property_focus == Some(field);
                if active {
                    node.set_value(state.ui.property_input.text());
                    tree.focus = NodeId(id);
                } else {
                    node.set_value(commit::property_focus_initial(field, panel));
                }
                if profile.layout.editable {
                    node.add_action(Action::Focus);
                    node.add_action(Action::Click);
                } else {
                    node.set_read_only();
                }
                node
            }
            Target::Action(action) => {
                let mut node = Node::new(Role::Button);
                let (en, zh) = match action {
                    A::PathStroke(Button::ToggleVisibility) if profile.paint_hidden(0) => {
                        ("Show stroke", "显示描边")
                    }
                    A::PathStroke(Button::ToggleVisibility) => ("Hide stroke", "隐藏描边"),
                    A::PathStroke(Button::TogglePaintVisibility(index))
                        if profile.paint_hidden(index) =>
                    {
                        ("Show stroke paint", "显示描边颜色")
                    }
                    A::PathStroke(Button::TogglePaintVisibility(_)) => {
                        ("Hide stroke paint", "隐藏描边颜色")
                    }
                    A::PathStroke(Button::Remove) => ("Remove stroke", "移除描边"),
                    A::PathStroke(Button::RemovePaint(_)) => {
                        ("Remove stroke paint", "移除描边颜色")
                    }
                    A::PathStroke(Button::Add) if profile.layout.style.is_some() => {
                        ("Add stroke paint", "添加描边颜色")
                    }
                    A::PathStroke(Button::Add) => ("Add stroke", "添加描边"),
                    _ => ("Stroke color swatch", "描边色样"),
                };
                node.set_label(label(super::super::shape_style::control_text(
                    panel.locale,
                    en,
                    zh,
                )));
                node.add_action(Action::Click);
                node
            }
        };
        let [a, b] = [rect.origin, rect.origin + rect.size];
        node.set_bounds(accesskit::Rect::new(
            a.x.into(),
            a.y.into(),
            b.x.into(),
            b.y.into(),
        ));
        children.push(NodeId(id));
        tree.nodes.push((NodeId(id), node));
    }
    if let Some((_, group)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        let mut all = group.children().to_vec();
        all.extend(children);
        group.set_children(all);
    }
}

fn target(host: &(impl NavigationHost + ?Sized), id: u64) -> Option<(PropertyPanel, Target, Rect)> {
    let (state, scene) = host.navigation_cached_scene();
    if !super::super::mixed_stroke_edges::available(state) {
        return None;
    }
    let (w, h, _) = host.navigation_metrics();
    let physical = host_canvas_geometry::property_panel_rect(state, w, h);
    let panel = PropertyPanel::for_selection_with_scene(state, scene)?;
    if !panel.path_stroke.as_ref()?.layout.editable {
        return None;
    }
    let (_, target, rect) = rows(&panel, physical)
        .into_iter()
        .find(|(entry, _, _)| *entry == id)?;
    Some((panel, target, rect))
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus_only: bool,
) -> Option<bool> {
    if !owns_focus(id) {
        return None;
    }
    let Some((_, control, _)) = target(host, id) else {
        return Some(false);
    };
    match control {
        Target::Input(field) if host.navigation_state().ui.property_focus == Some(field) => {
            return Some(false)
        }
        Target::Action(_) if focus_only => return Some(false),
        _ => {}
    }
    host.navigation_blur();
    let Some((panel, control, rect)) = target(host, id) else {
        return Some(false);
    };
    let (_, _, now) = host.navigation_metrics();
    match control {
        Target::Input(field) => commit::seed_workspace_input(
            host.navigation_state(),
            field,
            commit::property_focus_initial(field, &panel),
            now,
        ),
        Target::Action(A::OpenColorPicker(target)) => {
            host.navigation_state()
                .editor_ui
                .close_color_variable_picker();
            host.navigation_state()
                .open_color_picker(target, rect.origin.y);
        }
        Target::Action(action) => host.navigation_property_action(action),
    }
    host.navigation_invalidate();
    Some(true)
}
