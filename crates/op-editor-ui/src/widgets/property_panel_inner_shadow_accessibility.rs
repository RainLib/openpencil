//! Real Effects controls and the floating card's fields, with scoped IDs.

use std::hash::{DefaultHasher, Hash, Hasher};

use accesskit::{Action, HasPopup, Node, NodeId, Role, Toggled, TreeUpdate};

use super::*;
use crate::widgets::{property_panel_effects as effects, property_panel_sections::PropertyLabels};

const NAMESPACE: u64 = 0x0011_0000_0000_0000;

enum Control {
    Action(A),
    Swatch(Layout),
    Field(Field),
    TypeTrigger(Layout),
    TypeChoice(Kind),
    ShaderStatus,
}

struct Entry {
    id: NodeId,
    target: Control,
    bounds: Rect,
    label: String,
}

fn scoped_id(state: &EditorState, class: u8, index: usize) -> NodeId {
    let mut hash = DefaultHasher::new();
    (
        state.document_generation(),
        state.document_revision(),
        state.ui.active_page_index,
        &state.selection.anchor,
        class,
        index,
    )
        .hash(&mut hash);
    NodeId(NAMESPACE | (hash.finish() & ((1 << 48) - 1)))
}

fn clipped(rect: Rect, clip: Rect) -> Option<Rect> {
    let start = rect.origin.max(clip.origin);
    let end = (rect.origin + rect.size).min(clip.origin + clip.size);
    let size = end - start;
    (size.x > 0.0 && size.y > 0.0).then_some(Rect {
        origin: start,
        size,
    })
}

fn body_entries(state: &EditorState, panel: &PropertyPanel, rail: Rect) -> Vec<Entry> {
    if !model::available(state) || super::super::editor_menus::higher_surface(state, panel.now_ms) {
        return Vec::new();
    }
    let logical = panel.logical_rect(rail);
    let rows = panel.popup_action_rects(logical);
    let clip = body_clip(panel, rail);
    let kind_at = |index: usize| {
        panel
            .snapshot
            .effects
            .get(index)
            .and_then(|row| effects::inspector_kind(row.kind))
            .map(|kind| type_picker::label(state, kind))
    };
    let menu_open = state.editor_ui.effect_add_picker_open;
    let mut entries: Vec<_> = rows
        .into_iter()
        .filter_map(|(action, rect)| {
            let (class, index, label) = match action {
                A::ToggleEffectAddPicker => (1, 0, format!("{} +", tr(state, "effects.title"))),
                A::OpenInnerShadow(i) if !menu_open => (2, i, kind_at(i)?.to_owned()),
                A::SetEffectVisible(i, _) if !menu_open => (3, i, kind_at(i)?.to_owned()),
                A::RemoveEffect(i) if !menu_open => (
                    4,
                    i,
                    format!("{} {}", tr(state, "interactions.remove"), kind_at(i)?),
                ),
                _ => return None,
            };
            let bounds = clipped(panel.physical_rect(logical, rect), clip)?;
            Some(Entry {
                id: scoped_id(state, class, index),
                target: Control::Action(action),
                bounds,
                label,
            })
        })
        .collect();
    if let Some(menu) = panel.effect_add_menu_rect_logical(logical) {
        let labels = PropertyLabels::for_editor_ui(&state.editor_ui);
        entries.extend(panel.effect_add_menu_rows(menu).into_iter().filter_map(
            |(action, rect)| {
                let A::AddEffect(kind) = action else {
                    return None;
                };
                let bounds = clipped(panel.physical_rect(logical, rect), clip)?;
                let label =
                    super::super::property_panel_effects::effect_label(&labels, kind).to_owned();
                Some(Entry {
                    id: scoped_id(state, 5, kind as usize),
                    target: Control::Action(action),
                    bounds,
                    label,
                })
            },
        ));
    }
    entries
}

fn card_entries(state: &EditorState, layout: Layout) -> Vec<Entry> {
    let effect = model::index(state).unwrap();
    let mut entries = vec![Entry {
        id: scoped_id(state, 16, effect),
        target: Control::TypeTrigger(layout),
        bounds: layout.trigger(),
        label: type_picker::label(state, layout.kind).into(),
    }];
    if let Some(menu) = type_picker::open_menu(state, layout) {
        entries.extend(type_picker::KINDS.into_iter().map(|kind| Entry {
            id: scoped_id(state, 20 + type_picker::slot(kind) as u8, effect),
            target: Control::TypeChoice(kind),
            bounds: menu.row(kind),
            label: type_picker::label(state, kind).into(),
        }));
        return entries;
    }
    if has_shadow_fields(layout.kind) {
        entries.push(Entry {
            id: scoped_id(state, 6, effect),
            target: Control::Swatch(layout),
            bounds: layout.swatch(),
            label: tr(state, "effects.color").into(),
        });
    }
    if layout.empty_shader {
        entries.push(Entry {
            id: scoped_id(state, 17, effect),
            target: Control::ShaderStatus,
            bounds: layout.shader_status(),
            label: empty_shader_label(state).into(),
        });
    }
    entries.extend(
        fields(layout.kind)
            .iter()
            .copied()
            .enumerate()
            .map(|(slot, field)| {
                let label = match field {
                    HEX => tr(state, "effects.color").to_owned(),
                    OPACITY => tr(state, "appearance.opacity").to_owned(),
                    X => format!("{} X", tr(state, "effects.offset")),
                    Y => format!("{} Y", tr(state, "effects.offset")),
                    _ => tr(state, "effects.blur").to_owned(),
                };
                Entry {
                    id: scoped_id(
                        state,
                        if field == RADIUS { 15 } else { 10 + slot as u8 },
                        effect,
                    ),
                    target: Control::Field(field),
                    bounds: layout.field(field),
                    label,
                }
            }),
    );
    entries
}

fn node(role: Role, name: String, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(name);
    let end = rect.origin + rect.size;
    node.set_bounds(accesskit::Rect::new(
        f64::from(rect.origin.x),
        f64::from(rect.origin.y),
        f64::from(end.x),
        f64::from(end.y),
    ));
    node
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &PropertyPanel,
    rail: Rect,
    size: (f32, f32),
) {
    let mut children = Vec::new();
    let layout = (!super::super::editor_menus::higher_surface(state, panel.now_ms))
        .then(|| Layout::for_panel(state, panel, rail, size))
        .flatten();
    let type_menu_open =
        layout.is_some_and(|layout| type_picker::open_menu(state, layout).is_some());
    for entry in (!type_menu_open)
        .then(|| body_entries(state, panel, rail))
        .unwrap_or_default()
    {
        let mut control = node(Role::Button, entry.label, entry.bounds);
        control.add_action(Action::Click);
        match entry.target {
            Control::Action(A::ToggleEffectAddPicker) => {
                control.set_expanded(state.editor_ui.effect_add_picker_open)
            }
            Control::Action(A::OpenInnerShadow(i)) => {
                control.set_expanded(model::index(state) == Some(i))
            }
            Control::Action(A::SetEffectVisible(_, next)) => {
                control.set_toggled(if next { Toggled::False } else { Toggled::True })
            }
            _ => {}
        }
        children.push(entry.id);
        tree.nodes.push((entry.id, control));
    }
    if let Some(layout) = layout {
        children.push(extend_card(tree, state, layout));
    }
    if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        let mut existing = root.children().to_vec();
        existing.extend(children);
        root.set_children(existing);
    }
}

fn extend_card(tree: &mut TreeUpdate, state: &EditorState, layout: Layout) -> NodeId {
    let effect = model::index(state).unwrap();
    let mode = type_picker::mode(state);
    let menu = type_picker::open_menu(state, layout);
    let list_id = scoped_id(state, 19, effect);
    let mut options = Vec::new();
    let mut controls = Vec::new();
    for Entry {
        id,
        target,
        bounds,
        label,
    } in card_entries(state, layout)
    {
        let control = match target {
            Control::Field(field) => {
                let mut input = node(Role::TextInput, label, bounds);
                input.add_action(Action::Click);
                input.add_action(Action::Focus);
                let value = if field.focused(state) {
                    tree.focus = id;
                    state.ui.property_input.text().to_owned()
                } else {
                    field.value(state).unwrap_or_default()
                };
                input.set_value(value);
                input
            }
            Control::TypeTrigger(_) => {
                let mut trigger = node(Role::ComboBox, label, bounds);
                trigger.set_has_popup(HasPopup::Listbox);
                trigger.set_expanded(menu.is_some());
                trigger.add_action(Action::Click);
                trigger.add_action(Action::Focus);
                if menu.is_some() {
                    trigger.set_controls(vec![list_id]);
                } else if mode == Picker::Trigger {
                    tree.focus = id;
                }
                trigger
            }
            Control::TypeChoice(kind) => {
                let mut option = node(Role::ListBoxOption, label, bounds);
                option.set_selected(layout.kind == kind);
                if model::can_set_kind(state, kind) {
                    option.add_action(Action::Click);
                    option.add_action(Action::Focus);
                } else {
                    option.set_disabled();
                }
                if mode == Picker::Menu(kind) {
                    tree.focus = id;
                }
                options.push(id);
                tree.nodes.push((id, option));
                continue;
            }
            Control::ShaderStatus => node(Role::Status, label, bounds),
            _ => {
                let mut button = node(Role::Button, label, bounds);
                button.add_action(Action::Click);
                button
            }
        };
        controls.push(id);
        tree.nodes.push((id, control));
    }
    if let Some(menu) = menu {
        let mut list = node(
            Role::ListBox,
            tr(state, "effects.title").into(),
            menu.bounds,
        );
        list.set_children(options);
        controls.push(list_id);
        tree.nodes.push((list_id, list));
    }
    let id = scoped_id(state, 7, effect);
    let mut dialog = node(
        Role::Dialog,
        type_picker::label(state, layout.kind).into(),
        layout.bounds,
    );
    dialog.set_children(controls);
    tree.nodes.push((id, dialog));
    id
}

pub(crate) fn host_action(
    host: &mut impl NavigationHost,
    id: u64,
    focus_only: bool,
) -> Option<bool> {
    if id >> 48 != NAMESPACE >> 48 {
        return None;
    }
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let Some(panel) = PropertyPanel::for_selection_at(state, now) else {
        return Some(false);
    };
    if super::super::editor_menus::higher_surface(state, now) {
        return Some(false);
    }
    let rail = property_panel_rect(state, w, h);
    let layout = Layout::for_panel(state, &panel, rail, (w, h));
    let menu_open = layout.is_some_and(|layout| type_picker::open_menu(state, layout).is_some());
    let target = (!menu_open)
        .then(|| {
            body_entries(state, &panel, rail)
                .into_iter()
                .find(|entry| entry.id.0 == id)
        })
        .flatten()
        .or_else(|| {
            layout.and_then(|layout| {
                card_entries(state, layout)
                    .into_iter()
                    .find(|entry| entry.id.0 == id)
            })
        });
    let Some(entry) = target else {
        return Some(false);
    };
    if matches!(entry.target, Control::ShaderStatus)
        || focus_only
            && !matches!(
                entry.target,
                Control::Field(_) | Control::TypeTrigger(_) | Control::TypeChoice(_)
            )
    {
        return Some(false);
    }
    if matches!(&entry.target, Control::Field(field) if field.focused(state)) {
        return Some(true);
    }
    host.navigation_blur();
    host.navigation_state().close_color_picker();
    let changed = match entry.target {
        Control::Action(action) => {
            host.navigation_property_action(action);
            true
        }
        Control::Swatch(layout) => open_swatch(host.navigation_state(), layout),
        Control::Field(field) => field.focus(host.navigation_state(), now),
        Control::TypeTrigger(layout) if !focus_only => {
            type_picker::trigger(host.navigation_state(), layout)
        }
        Control::TypeTrigger(_) => {
            type_picker::take_header_focus(host.navigation_state(), Picker::Trigger);
            true
        }
        Control::TypeChoice(kind) if !focus_only => {
            type_picker::choose(host.navigation_state(), kind, (w, h))
        }
        Control::TypeChoice(kind) => {
            let state = host.navigation_state();
            model::can_set_kind(state, kind) && type_picker::set(state, Picker::Menu(kind))
        }
        Control::ShaderStatus => false,
    };
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}
