//! Real Effects controls and the floating card's fields, with scoped IDs.

use std::hash::{DefaultHasher, Hash, Hasher};

use accesskit::{Action, HasPopup, Node, NodeId, Role, Toggled, TreeUpdate};

use super::shader_geometry::{Element as ShaderElement, Part as ShaderPart};
use super::*;
use crate::widgets::{property_panel_effects as effects, property_panel_sections::PropertyLabels};
use op_editor_core::pen_glsl::ParameterKind;

const NAMESPACE: u64 = 0x0011_0000_0000_0000;

pub fn owns_focus(id: u64) -> bool {
    id >> 48 == NAMESPACE >> 48
}

enum Control {
    Action(A),
    Swatch(Layout),
    Field(Field),
    TypeTrigger(Layout),
    TypeChoice(Kind),
    BlendTrigger(Layout),
    BlendChoice(u8),
    Shader(Layout, ShaderElement),
}

#[derive(Clone, Copy)]
enum Menu {
    Type(type_picker::Menu),
    Blend(blend_picker::Menu),
}

fn menu_at(state: &EditorState, layout: Layout) -> Option<Menu> {
    blend_picker::open_menu(state, layout)
        .map(Menu::Blend)
        .or_else(|| type_picker::open_menu(state, layout).map(Menu::Type))
}

struct Entry {
    id: NodeId,
    target: Control,
    bounds: Rect,
    label: String,
}

fn scoped_id(state: &EditorState, class: u8, index: usize) -> NodeId {
    scoped_hash(state, class, index)
}

pub(super) fn scoped_hash(state: &EditorState, class: u8, index: impl Hash) -> NodeId {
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
    if (!model::available(state) && !shader_card::can_add(state))
        || super::super::editor_menus::higher_surface(state, panel.now_ms)
    {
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

fn card_entries(
    state: &EditorState,
    layout: Layout,
    menu: Option<Menu>,
    shader: Option<&shader_loaded::View>,
) -> Vec<Entry> {
    let effect = model::index(state).unwrap();
    let mut entries = Vec::new();
    if !matches!(menu, Some(Menu::Blend(_))) {
        entries.push(Entry {
            id: scoped_id(state, 16, effect),
            target: Control::TypeTrigger(layout),
            bounds: layout.trigger(),
            label: type_picker::label(state, layout.kind).into(),
        });
    }
    if let Some(bounds) = layout
        .blend_trigger()
        .filter(|_| !matches!(menu, Some(Menu::Type(_))))
    {
        entries.push(Entry {
            id: scoped_id(state, 30, effect),
            target: Control::BlendTrigger(layout),
            bounds,
            label: blend_picker::label(state, blend_picker::selected(state)).into(),
        });
    }
    match menu {
        Some(Menu::Type(menu)) => {
            entries.extend(type_picker::KINDS.into_iter().map(|kind| Entry {
                id: scoped_id(state, 20 + type_picker::slot(kind) as u8, effect),
                target: Control::TypeChoice(kind),
                bounds: menu.row(kind),
                label: type_picker::label(state, kind).into(),
            }));
            return entries;
        }
        Some(Menu::Blend(menu)) => {
            entries.extend(menu.rows().map(|row| Entry {
                id: scoped_id(state, 40 + row.index, effect),
                target: Control::BlendChoice(row.index),
                bounds: row.bounds,
                label: blend_picker::label(state, row.index).into(),
            }));
            return entries;
        }
        None => {}
    }
    if has_shadow_fields(layout.kind) {
        entries.push(Entry {
            id: scoped_id(state, 6, effect),
            target: Control::Swatch(layout),
            bounds: layout.swatch(),
            label: tr(state, "effects.color").into(),
        });
    }
    if let Some(body) = shader {
        entries.extend(body.elements().iter().copied().filter_map(|element| {
            Some(Entry {
                id: if element.key() < 16 {
                    scoped_id(state, 60 + element.key() as u8, effect)
                } else {
                    scoped_hash(state, 76, (effect, element.key()))
                },
                target: Control::Shader(layout, element),
                bounds: match shader_range::number_rect(body, element) {
                    Some(number) => body.visible_box(number)?,
                    None => body.visible(element)?,
                },
                label: element.label(state, body).into(),
            })
        }));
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

pub(super) fn node(role: Role, name: String, rect: Rect) -> Node {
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
    let menu = layout.and_then(|layout| menu_at(state, layout));
    for entry in menu
        .is_none()
        .then(|| body_entries(state, panel, rail))
        .unwrap_or_default()
    {
        let mut control = node(Role::Button, entry.label, entry.bounds);
        control.add_action(Action::Click);
        match entry.target {
            Control::Action(A::ToggleEffectAddPicker) => {
                use crate::widgets::property_panel::mixed_stroke_edges as edges;
                control.set_expanded(state.editor_ui.effect_add_picker_open);
                if panel.path_stroke.is_some() {
                    control.add_action(Action::Focus);
                    if edges::current_focus(state) == Some((edges::Edge::EffectsAdd, None)) {
                        tree.focus = entry.id;
                    }
                }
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
        children.push(extend_card(tree, state, layout, menu));
        if layout.kind == Kind::Shader && model::shader_color(state).is_some() {
            let view = shader_card::body(state, layout);
            children.extend(shader_color::accessibility::extend(
                tree, state, layout, &view,
            ));
        }
    }
    if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        let mut existing = root.children().to_vec();
        existing.extend(children);
        root.set_children(existing);
    }
}

fn combo(
    tree: &mut TreeUpdate,
    id: NodeId,
    label: String,
    bounds: Rect,
    list: Option<NodeId>,
    focused: bool,
    enabled: bool,
) -> Node {
    let mut trigger = node(Role::ComboBox, label, bounds);
    trigger.set_has_popup(HasPopup::Listbox);
    trigger.set_expanded(list.is_some());
    if enabled {
        trigger.add_action(Action::Click);
        trigger.add_action(Action::Focus);
    } else {
        trigger.set_disabled();
    }
    if let Some(list) = list {
        trigger.set_controls(vec![list]);
    } else if focused && enabled {
        tree.focus = id;
    }
    trigger
}

fn extend_card(
    tree: &mut TreeUpdate,
    state: &EditorState,
    layout: Layout,
    menu: Option<Menu>,
) -> NodeId {
    let effect = model::index(state).unwrap();
    let type_mode = type_picker::mode(state);
    let blend_mode = blend_picker::mode(state);
    let list_id = scoped_id(
        state,
        if matches!(menu, Some(Menu::Blend(_))) {
            31
        } else {
            19
        },
        effect,
    );
    let mut options = Vec::new();
    let mut controls = Vec::new();
    let shader =
        (layout.kind == Kind::Shader && menu.is_none()).then(|| shader_card::body(state, layout));
    for Entry {
        id,
        target,
        bounds,
        label,
    } in card_entries(state, layout, menu, shader.as_ref())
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
            Control::TypeTrigger(_) => combo(
                tree,
                id,
                label,
                bounds,
                matches!(menu, Some(Menu::Type(_))).then_some(list_id),
                type_mode == Picker::Trigger,
                true,
            ),
            Control::BlendTrigger(layout) => {
                let mut trigger = combo(
                    tree,
                    id,
                    label,
                    bounds,
                    matches!(menu, Some(Menu::Blend(_))).then_some(list_id),
                    blend_mode == BlendPicker::Trigger,
                    blend_picker::can_open(state, layout),
                );
                trigger.set_description(tr(state, "appearance.blendMode"));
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
                if type_mode == Picker::Menu(kind) {
                    tree.focus = id;
                }
                options.push(id);
                tree.nodes.push((id, option));
                continue;
            }
            Control::BlendChoice(index) => {
                let mut option = node(Role::ListBoxOption, label, bounds);
                option.add_action(Action::Click);
                option.add_action(Action::Focus);
                option.set_selected(blend_picker::selected(state) == index);
                option.set_position_in_set(usize::from(index) + 1);
                option.set_size_of_set(blend_picker::MODES.len());
                if matches!(blend_mode, BlendPicker::Menu { highlight, .. } if highlight == index) {
                    tree.focus = id;
                }
                options.push(id);
                tree.nodes.push((id, option));
                continue;
            }
            Control::Shader(_, element) => {
                let view = shader.as_ref().unwrap();
                let role = match element {
                    ShaderElement::Source => Role::TextInput,
                    ShaderElement::Parameter(i, ShaderPart::Value)
                        if view.parameter(i).kind == ParameterKind::Boolean =>
                    {
                        Role::Switch
                    }
                    ShaderElement::Parameter(_, ShaderPart::Value | ShaderPart::ImageReference) => {
                        Role::TextInput
                    }
                    ShaderElement::SourceStatus => Role::Status,
                    ShaderElement::Parameter(_, ShaderPart::ImageLocate) => Role::Button,
                    ShaderElement::Tip if shader_card::notice(state).is_some() => Role::Status,
                    _ if element.interactive() => Role::Button,
                    _ => Role::Label,
                };
                let mut control = if let ShaderElement::Swatch(i) = element {
                    let mut swatch = node(Role::Button, format!("{label} swatch"), bounds);
                    swatch.set_has_popup(HasPopup::Dialog);
                    swatch
                        .set_expanded(model::shader_color(state).is_some_and(|p| p.parameter == i));
                    swatch
                } else {
                    node(role, label, bounds)
                };
                if element.interactive() {
                    control.add_action(Action::Click);
                    control.add_action(Action::Focus);
                    if shader_card::focused(state, element) {
                        tree.focus = id;
                    }
                } else if matches!(element, ShaderElement::Suggestion(_)) {
                    control.set_description(shader_card::unavailable(state));
                } else if matches!(
                    element,
                    ShaderElement::Parameter(_, ShaderPart::ImageLocate)
                ) {
                    control.set_disabled();
                }
                if element == ShaderElement::Source {
                    control.set_value(shader_card::source_value(state));
                }
                match element {
                    ShaderElement::Parameter(i, ShaderPart::Mode(mode)) => {
                        control.set_description(shader_loaded::name(view.parameter(i)));
                        control.set_toggled(toggled(view.mode(i) == Some(mode)));
                    }
                    ShaderElement::Parameter(i, ShaderPart::Value) if role == Role::Switch => {
                        control.set_toggled(toggled(shader_loaded::checked(state, i)));
                    }
                    ShaderElement::Parameter(i, ShaderPart::Value | ShaderPart::ImageReference) => {
                        if matches!(
                            element,
                            ShaderElement::Parameter(_, ShaderPart::ImageReference)
                        ) {
                            control.set_description(shader_loaded::name(view.parameter(i)));
                        }
                        control.set_value(shader_loaded::value(state, i));
                    }
                    _ => {}
                }
                control
            }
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
        let (bounds, key, count) = match menu {
            Menu::Type(menu) => (menu.bounds, "effects.title", type_picker::KINDS.len()),
            Menu::Blend(menu) => (
                menu.bounds(),
                "appearance.blendMode",
                blend_picker::MODES.len(),
            ),
        };
        let mut list = node(Role::ListBox, tr(state, key).into(), bounds);
        list.set_size_of_set(count);
        list.set_children(options);
        controls.push(list_id);
        tree.nodes.push((list_id, list));
    }
    let id = scoped_id(state, 7, effect);
    let modal = match menu {
        Some(Menu::Blend(menu)) => Some(menu.bounds()),
        _ => None,
    };
    let bounds = modal.map_or(layout.bounds, |menu| {
        let origin = layout.bounds.origin.min(menu.origin);
        let end = (layout.bounds.origin + layout.bounds.size).max(menu.origin + menu.size);
        Rect {
            origin,
            size: end - origin,
        }
    });
    let mut dialog = node(
        Role::Dialog,
        type_picker::label(state, layout.kind).into(),
        bounds,
    );
    if modal.is_some() {
        dialog.set_modal();
    }
    dialog.set_children(controls);
    tree.nodes.push((id, dialog));
    id
}

fn toggled(value: bool) -> Toggled {
    if value {
        Toggled::True
    } else {
        Toggled::False
    }
}

pub(crate) fn host_action(
    host: &mut impl NavigationHost,
    id: u64,
    focus_only: bool,
) -> Option<bool> {
    if !owns_focus(id) {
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
    if model::shader_color(state).is_some() {
        let changed = layout.is_some_and(|layout| {
            shader_color::accessibility::action(state, layout, id, focus_only, now)
        });
        if changed {
            host.navigation_invalidate();
        }
        return Some(changed);
    }
    let menu = layout.and_then(|layout| menu_at(state, layout));
    let target = menu
        .is_none()
        .then(|| {
            body_entries(state, &panel, rail)
                .into_iter()
                .find(|entry| entry.id.0 == id)
        })
        .flatten()
        .or_else(|| {
            layout.and_then(|layout| {
                let shader = (layout.kind == Kind::Shader && menu.is_none())
                    .then(|| shader_card::body(state, layout));
                card_entries(state, layout, menu, shader.as_ref())
                    .into_iter()
                    .find(|entry| entry.id.0 == id)
            })
        });
    let Some(entry) = target else {
        return Some(false);
    };
    if focus_only
        && panel.path_stroke.is_some()
        && matches!(entry.target, Control::Action(A::ToggleEffectAddPicker))
    {
        use crate::widgets::property_panel::mixed_stroke_edges as edges;
        if edges::current_focus(state) == Some((edges::Edge::EffectsAdd, None)) {
            return Some(false);
        }
        host.navigation_blur();
        edges::focus(host.navigation_state(), edges::Edge::EffectsAdd, None);
        host.navigation_invalidate();
        return Some(true);
    }
    let shader_action =
        matches!(entry.target, Control::Shader(_, element) if element.interactive());
    if matches!(entry.target, Control::Shader(..)) && !shader_action
        || focus_only
            && !shader_action
            && !matches!(
                entry.target,
                Control::Field(_)
                    | Control::TypeTrigger(_)
                    | Control::TypeChoice(_)
                    | Control::BlendTrigger(_)
                    | Control::BlendChoice(_)
            )
        || matches!(&entry.target, Control::BlendTrigger(layout) if !blend_picker::can_open(state, *layout))
    {
        return Some(false);
    }
    if matches!(&entry.target, Control::Field(field) if field.focused(state)) {
        return Some(true);
    }
    if matches!(&entry.target, Control::Shader(_, element) if shader_card::text_focused(state, *element))
    {
        return Some(true);
    }
    let shader_target = shader_action
        .then(|| shader_input::BlurScope::capture(state))
        .flatten();
    if shader_action {
        shader_range::cancel(host);
    }
    host.navigation_blur();
    if shader_action && !shader_target.is_some_and(|target| target.allows(host.navigation_state()))
    {
        return Some(false);
    }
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
        Control::BlendTrigger(layout) if !focus_only => {
            blend_picker::trigger(host.navigation_state(), layout)
        }
        Control::BlendTrigger(_) => {
            blend_picker::focus_trigger(host.navigation_state());
            true
        }
        Control::BlendChoice(index) if !focus_only => {
            blend_picker::choose(host.navigation_state(), index)
        }
        Control::BlendChoice(index) => match menu {
            Some(Menu::Blend(menu)) => {
                blend_picker::focus_row(host.navigation_state(), menu, index);
                true
            }
            _ => false,
        },
        Control::Shader(layout, element) => {
            shader_card::activate(host, layout, element, focus_only)
        }
    };
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}
