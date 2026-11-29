//! Real Effects controls and the floating card's fields, with scoped IDs.

use std::hash::{DefaultHasher, Hash, Hasher};

use accesskit::{Action, Node, NodeId, Role, Toggled, TreeUpdate};

use super::*;
use crate::widgets::property_panel::EffectKind;
use crate::widgets::property_panel_sections::PropertyLabels;

const NAMESPACE: u64 = 0x0011_0000_0000_0000;

enum Control {
    Action(A),
    Swatch(Layout),
    Field(Field),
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
    let is_inner = |index: usize| {
        panel
            .snapshot
            .effects
            .get(index)
            .is_some_and(|row| row.kind == EffectKind::InnerShadow)
    };
    let label = tr(state, "effects.addInnerShadow");
    let menu_open = state.editor_ui.effect_add_picker_open;
    let mut entries: Vec<_> = rows
        .into_iter()
        .filter_map(|(action, rect)| {
            let (class, index, label) = match action {
                A::ToggleEffectAddPicker => (1, 0, format!("{} +", tr(state, "effects.title"))),
                A::OpenInnerShadow(i) if !menu_open => (2, i, label.to_owned()),
                A::SetEffectVisible(i, _) if !menu_open && is_inner(i) => (3, i, label.to_owned()),
                A::RemoveEffect(i) if !menu_open && is_inner(i) => (
                    4,
                    i,
                    format!("{} {label}", tr(state, "interactions.remove")),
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

fn popup_entries(state: &EditorState, layout: Layout) -> impl Iterator<Item = Entry> + '_ {
    let effect = model::index(state).unwrap();
    let swatch = Entry {
        id: scoped_id(state, 6, effect),
        target: Control::Swatch(layout),
        bounds: layout.swatch(),
        label: tr(state, "effects.color").into(),
    };
    std::iter::once(swatch).chain(FIELDS.into_iter().enumerate().map(move |(slot, field)| {
        let label = match field {
            HEX => tr(state, "effects.color").to_owned(),
            OPACITY => tr(state, "appearance.opacity").to_owned(),
            X => format!("{} X", tr(state, "effects.offset")),
            Y => format!("{} Y", tr(state, "effects.offset")),
            _ => tr(state, "effects.blur").to_owned(),
        };
        Entry {
            id: scoped_id(state, 10 + slot as u8, effect),
            target: Control::Field(field),
            bounds: layout.field(field),
            label,
        }
    }))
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
    for entry in body_entries(state, panel, rail) {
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
    if !super::super::editor_menus::higher_surface(state, panel.now_ms) {
        if let Some(layout) = Layout::for_panel(state, panel, rail, size) {
            let mut fields = Vec::new();
            for entry in popup_entries(state, layout) {
                let is_field = matches!(entry.target, Control::Field(_));
                let mut control = node(
                    if is_field {
                        Role::TextInput
                    } else {
                        Role::Button
                    },
                    entry.label,
                    entry.bounds,
                );
                control.add_action(Action::Click);
                if let Control::Field(field) = entry.target {
                    control.add_action(Action::Focus);
                    let value = if field.focused(state) {
                        tree.focus = entry.id;
                        state.ui.property_input.text().to_owned()
                    } else {
                        field.value(state).unwrap_or_default()
                    };
                    control.set_value(value);
                }
                fields.push(entry.id);
                tree.nodes.push((entry.id, control));
            }
            let id = scoped_id(state, 7, model::index(state).unwrap());
            let mut dialog = node(
                Role::Dialog,
                tr(state, "effects.addInnerShadow").into(),
                layout.bounds,
            );
            dialog.set_children(fields);
            children.push(id);
            tree.nodes.push((id, dialog));
        }
    }
    if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        let mut existing = root.children().to_vec();
        existing.extend(children);
        root.set_children(existing);
    }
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
    let target = body_entries(state, &panel, rail)
        .into_iter()
        .find(|entry| entry.id.0 == id)
        .or_else(|| {
            Layout::for_panel(state, &panel, rail, (w, h))
                .and_then(|layout| popup_entries(state, layout).find(|entry| entry.id.0 == id))
        });
    let Some(entry) = target else {
        return Some(false);
    };
    if focus_only && !matches!(entry.target, Control::Field(_)) {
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
    };
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}
