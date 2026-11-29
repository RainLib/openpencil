//! Foreground semantic controls for the same swatch surface as physical input.

use accesskit::{Action, HasPopup, NodeId, Role, TreeUpdate};

use super::{field_focused, focus, for_card, set_format, toggle_format, Focus, Format, Popup};
use crate::widgets::property_panel_inner_shadow::accessibility::{node, scoped_hash};
use crate::widgets::property_panel_inner_shadow::{
    model, shader_card, shader_loaded, EditorState, Layout, NavigationHost,
};
use op_editor_core::inner_shadow::ShaderColorPicker;
use op_editor_core::primary_gradient::GradientField;

const DIALOG: u8 = 101;
const CONTROL: u8 = 102;
const LIST: u8 = 103;
const OPTION: u8 = 104;

fn id(state: &EditorState, picker: &ShaderColorPicker, class: u8, control: usize) -> NodeId {
    scoped_hash(
        state,
        class,
        (
            model::index(state),
            picker.session,
            picker.parameter,
            picker.format as u8,
            control,
        ),
    )
}

fn controls(picker: &ShaderColorPicker) -> impl Iterator<Item = Focus> {
    [Focus::Plane, Focus::Hue, Focus::Pipette, Focus::Format]
        .into_iter()
        .chain((0..picker.fields().count()).map(Focus::Input))
}

fn channel(field: GradientField) -> &'static str {
    match field {
        GradientField::Red(_) => "Red",
        GradientField::Green(_) => "Green",
        GradientField::Blue(_) => "Blue",
        GradientField::Hue(_) => "Hue channel",
        GradientField::Saturation(_) => "Saturation",
        GradientField::Lightness(_) => "Lightness",
        GradientField::PickerHex(_) => "HEX color",
        GradientField::Css(_) => "CSS color",
        _ => "",
    }
}

fn value(state: &EditorState, field: GradientField) -> String {
    if field_focused(state, field) {
        state.ui.property_input.text().to_owned()
    } else {
        model::shader_color_field_value(state, field).unwrap_or_default()
    }
}

pub(in crate::widgets::property_panel_inner_shadow) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    layout: Layout,
    view: &shader_loaded::View,
) -> Option<NodeId> {
    let picker = model::shader_color(state)?;
    let popup = for_card(state, layout, view)?;
    let mut children = vec![];
    let format = picker.format;
    let list = picker.menu.map(|_| id(state, picker, LIST, 0));
    for (i, target) in controls(picker).enumerate() {
        let control = id(state, picker, CONTROL, i);
        let (role, title) = match target {
            Focus::Plane => (Role::Group, "Color plane"),
            Focus::Hue => (Role::Slider, "Hue"),
            Focus::Pipette => (Role::Button, "Eyedropper"),
            Focus::Format => (Role::ComboBox, format.name()),
            Focus::Input(i) => (Role::TextInput, channel(picker.fields().nth(i)?)),
        };
        let mut n = node(role, title.into(), popup.control(target, format));
        n.add_action(Action::Focus);
        if target != Focus::Pipette {
            n.add_action(Action::Click);
        }
        match target {
            Focus::Plane => {
                n.set_description("Left and right adjust saturation. Up and down adjust value.")
            }
            Focus::Hue => {
                n.set_min_numeric_value(0.0);
                n.set_max_numeric_value(360.0);
                n.set_numeric_value(f64::from(picker.hsv[0]));
            }
            Focus::Pipette => n.set_description("Screen sampling is unavailable"),
            Focus::Input(i) => n.set_value(value(state, picker.fields().nth(i)?)),
            Focus::Format => {
                n.set_has_popup(HasPopup::Listbox);
                n.set_expanded(list.is_some());
                if let Some(list) = list {
                    n.set_controls(vec![list]);
                }
            }
        }
        if picker.menu.is_none() && picker.focus == target {
            tree.focus = control;
        }
        children.push(control);
        tree.nodes.push((control, n));
    }
    if let (Some(list), Some(highlight)) = (list, picker.menu) {
        let mut options = vec![];
        for (i, option) in Format::ALL.into_iter().enumerate() {
            let which = id(state, picker, OPTION, i);
            let mut n = node(Role::ListBoxOption, option.name().into(), popup.option(i));
            n.add_action(Action::Focus);
            n.add_action(Action::Click);
            n.set_selected(format == option);
            if highlight == option {
                tree.focus = which;
            }
            options.push(which);
            tree.nodes.push((which, n));
        }
        let mut n = node(Role::ListBox, "Color format".into(), popup.menu());
        n.set_children(options);
        children.push(list);
        tree.nodes.push((list, n));
    }
    let dialog = id(state, picker, DIALOG, 0);
    let mut n = node(Role::Dialog, format.name().into(), popup.frame);
    n.set_modal();
    n.set_children(children);
    tree.nodes.push((dialog, n));
    Some(dialog)
}

pub(crate) fn owns(host: &mut impl NavigationHost) -> bool {
    let (w, h, now) = host.navigation_metrics();
    super::at(host.navigation_state(), (w, h), now).is_some()
}

pub(in crate::widgets::property_panel_inner_shadow) fn action(
    state: &mut EditorState,
    layout: Layout,
    target: u64,
    focus_only: bool,
    now: u64,
) -> bool {
    let Some(picker) = model::shader_color(state) else {
        return false;
    };
    if for_card(state, layout, &shader_card::body(state, layout)).is_none() {
        return false;
    }
    if let Some(option) = picker.menu.and_then(|_| {
        Format::ALL
            .into_iter()
            .enumerate()
            .find_map(|(i, option)| (id(state, picker, OPTION, i).0 == target).then_some(option))
    }) {
        if focus_only {
            model::shader_color_mut(state).unwrap().menu = Some(option);
        } else {
            set_format(state, option);
        }
        return true;
    }
    let Some(control) = controls(picker)
        .enumerate()
        .find_map(|(i, control)| (id(state, picker, CONTROL, i).0 == target).then_some(control))
    else {
        return false;
    };
    if control == Focus::Pipette && !focus_only {
        return false;
    }
    if control == Focus::Format && !focus_only {
        toggle_format(state, now);
    } else {
        model::shader_color_mut(state).unwrap().menu = None;
        focus(state, control, now);
    }
    true
}
