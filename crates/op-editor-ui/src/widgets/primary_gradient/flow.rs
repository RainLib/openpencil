use super::geometry::Layout;
use crate::layout_scene::LayoutScene;
use crate::widgets::{
    property_panel_commit as draft, PropertyPanel, PropertyPanelAction as Action,
};
use crate::{Point2D, Rect};
use op_editor_core::primary_gradient::{
    self as model, GradientDragKind as Drag, GradientField as F, StopColorFormat,
};
use op_editor_core::{EditorState, FillType, PropertyFocus};

/// Returning Closed lets the host repaint and continue dispatching the same
/// press to the control outside the popover that the user actually clicked.
#[derive(Debug, PartialEq)]
pub enum Press {
    Pass,
    Closed,
    Handled,
    Action(Action),
}

fn layout(
    state: &EditorState,
    scene: &LayoutScene,
    inspector: Rect,
    w: f32,
    h: f32,
) -> Option<Layout> {
    model::session(state)?;
    let panel = PropertyPanel::for_selection_with_scene(state, scene)?;
    Layout::from_editor(state, &panel, inspector, w, h)
}

pub fn covers_canvas_point(
    state: &EditorState,
    scene: &LayoutScene,
    inspector: Rect,
    size: (f32, f32),
    point: Point2D,
) -> bool {
    layout(state, scene, inspector, size.0, size.1)
        .is_some_and(|layout| layout.frame.contains(point))
}

pub(super) fn commit(state: &mut EditorState) {
    if matches!(
        state.ui.property_focus,
        Some(PropertyFocus::LinearGradient(_))
    ) {
        draft::commit_property_focus(state, |_| {
            unreachable!("only gradient drafts enter this scope")
        });
    }
}

fn focus(state: &mut EditorState, field: F, now: u64) {
    let Some(value) = model::stops(state)
        .and_then(|stops| stops.get(field.row()))
        .map(|s| model::field_value(field, s))
    else {
        return;
    };
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    ui.active_stop = Some(field.row());
    ui.swatch_focus = None;
    ui.format_focus = false;
    draft::seed_workspace_input(state, PropertyFocus::LinearGradient(field), value, now);
}

fn close_nested(state: &mut EditorState) -> bool {
    let Some(ui) = state.ui.gradient_inspector.as_mut() else {
        return false;
    };
    let Some(row) = ui.nested_stop.take() else {
        return false;
    };
    ui.swatch_focus = Some(row);
    ui.format_focus = false;
    ui.format_menu = None;
    model::discard_draft(state);
    true
}

pub fn sync(state: &mut EditorState) -> bool {
    if state.ui.gradient_inspector.is_none() {
        return false;
    }
    if model::session(state).is_none()
        || state.editor_ui.property_tab != op_editor_core::PropertyTab::Design
        || state.editor_ui.home.visible
        || state.editor_ui.preview.mode
    {
        return model::close(state);
    }
    if let Some(count) = model::stops(state).map(|stops| stops.len()) {
        if let Some(ui) = state.ui.gradient_inspector.as_mut() {
            ui.active_stop = ui.active_stop.filter(|&i| i < count);
            ui.swatch_focus = ui.swatch_focus.filter(|&i| i < count);
            if ui.nested_stop.is_some_and(|i| i >= count) {
                close_nested(state);
                return true;
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub fn press(
    state: &mut EditorState,
    scene: &LayoutScene,
    inspector: Rect,
    w: f32,
    h: f32,
    point: Point2D,
    now: u64,
) -> Press {
    let Some(current) = layout(state, scene, inspector, w, h) else {
        return if sync(state) {
            Press::Closed
        } else {
            Press::Pass
        };
    };
    let ui = model::session(state).unwrap();
    let nested_stop = ui.nested_stop;
    let format = ui.color_format;
    let list_open = ui.format_menu.is_some();
    if let Some(i) = nested_stop.filter(|_| list_open) {
        let picker = current.nested(i);
        // The list visually overhangs the nested picker and the stop rows.
        // Its options must win over both of those lower press surfaces.
        if picker.format_menu.contains(point) {
            if let Some(which) = StopColorFormat::ALL
                .into_iter()
                .enumerate()
                .find_map(|(i, f)| picker.format_option(i).contains(point).then_some(f))
            {
                model::set_color_format(state, which);
            }
            return Press::Handled;
        }
        state.ui.gradient_inspector.as_mut().unwrap().format_menu = None;
        if picker.format.contains(point) {
            return Press::Handled;
        }
    }
    if inspector.contains(point) {
        commit(state);
        model::close(state);
        return if current.entry.contains(point) {
            Press::Handled
        } else {
            Press::Closed
        };
    }
    if let Some(i) = nested_stop {
        let nested = current.nested(i);
        if nested.frame.contains(point) {
            if nested.format.contains(point) {
                open_format_menu(state);
                return Press::Handled;
            }
            commit(state);
            state.ui.gradient_inspector.as_mut().unwrap().format_focus = false;
            for (column, field) in format.fields(i).enumerate() {
                if nested.input(format, column).contains(point) {
                    focus(state, field, now);
                    return Press::Handled;
                }
            }
            for (kind, rect) in [
                (Drag::SaturationValue, nested.sv),
                (Drag::Hue, nested.hue),
                (Drag::Alpha, nested.alpha),
            ] {
                if rect.contains(point) && model::begin_drag(state, kind, i) {
                    model::update_drag(
                        state,
                        (point.x - rect.origin.x) / rect.size.x,
                        (point.y - rect.origin.y) / rect.size.y,
                    );
                    return Press::Handled;
                }
            }
            return Press::Handled;
        }
        commit(state);
        close_nested(state);
        if !current.frame.contains(point) {
            return Press::Closed;
        }
    }
    if model::session(state).unwrap().type_menu_open {
        state.ui.gradient_inspector.as_mut().unwrap().type_menu_open = false;
        for i in 0..4 {
            if current.menu_row(i).contains(point) {
                return if i == 1 {
                    convert(state, FillType::RadialGradient)
                } else {
                    Press::Handled
                };
            }
        }
        return if current.frame.contains(point) {
            Press::Handled
        } else {
            Press::Closed
        };
    }
    if !current.frame.contains(point) {
        return Press::Pass;
    }
    commit(state);
    let current = layout(state, scene, inspector, w, h).unwrap_or(current);
    state.ui.gradient_inspector.as_mut().unwrap().swatch_focus = None;
    for (i, kind) in [
        FillType::Solid,
        FillType::LinearGradient,
        FillType::Image,
        FillType::Shader,
    ]
    .into_iter()
    .enumerate()
    {
        if current.tab(i).contains(point) {
            return if i == 1 {
                Press::Handled
            } else {
                convert(state, kind)
            };
        }
    }
    if current.blend().contains(point) {
        model::close(state);
        return Press::Action(Action::ToggleCompositingPicker(
            crate::widgets::property_panel::CompositingTarget::FillBlend(0),
        ));
    }
    if current.selector().contains(point) {
        state.ui.gradient_inspector.as_mut().unwrap().type_menu_open = true;
        return Press::Handled;
    }
    if current.add().contains(point) {
        model::insert(state, None);
        return Press::Handled;
    }
    let handle = model::stops(state)
        .unwrap()
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, s)| current.handle(s.offset).contains(point).then_some(i));
    if let Some(i) = handle {
        if model::begin_drag(state, Drag::Position, i) {
            state.ui.gradient_inspector.as_mut().unwrap().drag_origin_x = point.x;
        }
    } else if current.rail().contains(point) {
        model::insert(state, Some(current.hit_rail(point)));
    } else if current.row_list().contains(point) {
        for i in current.rows() {
            let row = current.row(i);
            if row.swatch.contains(point) {
                let ui = state.ui.gradient_inspector.as_mut().unwrap();
                ui.nested_stop = Some(i);
                ui.active_stop = Some(i);
                // Non-text focus starts on the popup surface, not on a
                // draft that an Escape would accidentally commit.
                return Press::Handled;
            }
            if row.remove.contains(point) {
                model::remove(state, i);
                return Press::Handled;
            }
            for (field, rect) in [
                (F::Position(i), row.position),
                (F::Hex(i), row.hex),
                (F::Opacity(i), row.opacity),
            ] {
                if rect.contains(point) {
                    focus(state, field, now);
                    return Press::Handled;
                }
            }
        }
    }
    Press::Handled
}

fn convert(state: &mut EditorState, fill_type: FillType) -> Press {
    model::close(state);
    Press::Action(Action::SetFillType {
        index: 0,
        fill_type,
    })
}

pub fn drag(
    state: &mut EditorState,
    scene: &LayoutScene,
    inspector: Rect,
    w: f32,
    h: f32,
    point: Point2D,
) -> Option<bool> {
    let kind = model::drag_kind(state)?;
    if kind == Drag::CanvasPosition {
        return None;
    }
    let Some(layout) = layout(state, scene, inspector, w, h) else {
        return Some(model::cancel_drag(state));
    };
    let ui = model::session(state).unwrap();
    if kind == Drag::Position {
        let delta = (point.x - ui.drag_origin_x) / layout.rail().size.x;
        return Some(model::update_drag(state, delta, 0.0));
    }
    let nested = layout.nested(ui.nested_stop?);
    let rect = match kind {
        Drag::SaturationValue => nested.sv,
        Drag::Hue => nested.hue,
        Drag::Alpha => nested.alpha,
        Drag::Position | Drag::CanvasPosition => unreachable!(),
    };
    Some(model::update_drag(
        state,
        (point.x - rect.origin.x) / rect.size.x,
        (point.y - rect.origin.y) / rect.size.y,
    ))
}

pub fn release(state: &mut EditorState) -> bool {
    model::finish_drag(state)
}

pub fn escape(state: &mut EditorState) -> bool {
    if model::session(state).is_none() {
        return false;
    }
    if model::cancel_drag(state) {
        return true;
    }
    if close_nested(state) {
        return true;
    }
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    if std::mem::take(&mut ui.type_menu_open) {
        return true;
    }
    model::close(state)
}

/// Empty canvas was non-dismissing in the reference. Hit-tested objects,
/// pans and unrelated chrome still reach their original dispatch tiers.
pub fn keep_empty_canvas(state: &mut EditorState) -> bool {
    if model::session(state).is_none() {
        return false;
    }
    commit(state);
    state.editor_ui.last_canvas_click = None;
    true
}

pub fn tab(
    state: &mut EditorState,
    scene: &LayoutScene,
    inspector: Rect,
    w: f32,
    h: f32,
    backward: bool,
    now: u64,
) -> bool {
    let Some(layout) = layout(state, scene, inspector, w, h) else {
        return false;
    };
    if model::drag_kind(state).is_some() || model::endpoint_drag_kind(state).is_some() {
        return true;
    }
    if model::session(state).unwrap().format_menu.is_some() {
        return true;
    }
    let previous = match state.ui.property_focus {
        Some(PropertyFocus::LinearGradient(f)) => Some(f),
        _ => None,
    };
    commit(state);
    let ui = model::session(state).unwrap();
    if let Some(i) = ui.nested_stop {
        let fields: Vec<_> = ui.color_format.fields(i).collect();
        let from = fields.iter().position(|&f| Some(f) == previous);
        let to = match (from, backward) {
            (Some(i), true) => i.checked_sub(1).and_then(|i| fields.get(i)),
            (Some(i), false) => fields.get(i + 1),
            (None, true) => fields.last(),
            (None, false) => fields.first(),
        };
        if let Some(&which) = to {
            focus(state, which, now);
        } else {
            focus_format(state);
        }
        return true;
    }
    let fields: Vec<_> = (0..layout.count)
        .flat_map(|i| [F::Position(i), F::Hex(i), F::Opacity(i)])
        .collect();
    let from = if let Some(F::Position(i)) = previous {
        Some(F::Position(ui.active_stop.unwrap_or(i)))
    } else {
        previous
    };
    let to = if let Some(i) = ui.swatch_focus {
        Some(if backward { F::Position(i) } else { F::Hex(i) })
    } else if let Some(index) = fields.iter().position(|f| Some(*f) == from) {
        let step = if backward { fields.len() - 1 } else { 1 };
        fields.get((index + step) % fields.len()).copied()
    } else if backward {
        fields.last().copied()
    } else {
        fields.first().copied()
    };
    if let Some(which) = to {
        state.ui.gradient_inspector.as_mut().unwrap().scroll = layout.reveal(which.row());
        focus(state, which, now);
    }
    true
}

pub(super) fn focus_format(state: &mut EditorState) -> bool {
    if model::session(state)
        .and_then(|ui| ui.nested_stop)
        .is_none()
    {
        return false;
    }
    // Moving into the representation selector is not a text commit.
    model::discard_draft(state);
    state.ui.gradient_inspector.as_mut().unwrap().format_focus = true;
    true
}

fn open_format_menu(state: &mut EditorState) -> bool {
    if !focus_format(state) {
        return false;
    }
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    ui.format_menu = Some(ui.color_format);
    true
}

pub fn owns_format_keyboard(state: &EditorState) -> bool {
    model::session(state).is_some_and(|ui| ui.format_focus && ui.nested_stop.is_some())
}

/// Arrow keys on the combo/list never nudge the selected artwork.
pub fn step_format(state: &mut EditorState, dy: f32) -> bool {
    if !owns_format_keyboard(state) {
        return false;
    }
    if dy == 0.0 {
        return true;
    }
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    let Some(current) = ui.format_menu else {
        return open_format_menu(state);
    };
    let all = StopColorFormat::ALL;
    let index = all.iter().position(|&f| f == current).unwrap();
    let advance = if dy > 0.0 { 1 } else { all.len() - 1 };
    ui.format_menu = Some(all[(index + advance) % all.len()]);
    true
}

pub fn activate_focused(state: &mut EditorState) -> bool {
    if owns_format_keyboard(state) {
        if let Some(format) = model::session(state).unwrap().format_menu {
            return model::set_color_format(state, format);
        }
        return open_format_menu(state);
    }
    let Some(i) = model::session(state).and_then(|ui| ui.swatch_focus) else {
        return false;
    };
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    ui.swatch_focus = None;
    ui.nested_stop = Some(i);
    ui.active_stop = Some(i);
    true
}

pub fn wheel(
    state: &mut EditorState,
    scene: &LayoutScene,
    inspector: Rect,
    w: f32,
    h: f32,
    point: Point2D,
    dy: f32,
) -> bool {
    let Some(layout) = layout(state, scene, inspector, w, h) else {
        return false;
    };
    let ui = model::session(state).unwrap();
    if ui.nested_stop.is_some_and(|i| {
        let g = layout.nested(i);
        g.frame.contains(point) || (ui.format_menu.is_some() && g.format_menu.contains(point))
    }) {
        return true;
    }
    if !layout.frame.contains(point) {
        return false;
    }
    if model::drag_kind(state).is_none() && model::session(state).unwrap().nested_stop.is_none() {
        let ui = state.ui.gradient_inspector.as_mut().unwrap();
        ui.scroll = (layout.scroll + dy).clamp(0.0, layout.max_scroll());
    }
    true
}
