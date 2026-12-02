//! Roving focus for the floating effect card and its two independent pickers.

use super::*;

fn keyboard_layout(state: &EditorState, size: (f32, f32), now: u64) -> Option<Layout> {
    if state.ui.color_picker.is_some()
        || state.chat.focused
        || super::super::editor_menus::higher_surface(state, now)
    {
        return None;
    }
    layout_at(state, size)
}

pub fn tab(host: &mut (impl NavigationHost + ?Sized), backward: bool) -> bool {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let Some(layout) = keyboard_layout(state, (w, h), now) else {
        return false;
    };
    if layout.kind == Kind::Shader {
        return shader_card::tab(host, layout, backward);
    }
    let blend = layout.blend_trigger().is_some() && blend_picker::can_open(state, layout);
    let field_offset = if blend { 2 } else { 1 };
    let fields = fields(layout.kind);
    let count = fields.len() + field_offset;
    let current = if type_picker::mode(state) != Picker::Idle {
        Some(0)
    } else if blend && blend_picker::mode(state) != BlendPicker::Idle {
        Some(1)
    } else {
        fields
            .iter()
            .position(|field| field.focused(state))
            .map(|i| i + field_offset)
    };
    let next = match (current, backward) {
        (Some(i), false) => (i + 1) % count,
        (Some(i), true) => (i + count - 1) % count,
        (None, false) => 0,
        (None, true) => count - 1,
    };
    host.navigation_blur();
    let state = host.navigation_state();
    match next {
        0 => {
            type_picker::take_header_focus(state, Picker::Trigger);
        }
        1 if blend => {
            blend_picker::focus_trigger(state);
        }
        i => {
            fields[i - field_offset].focus(state, now);
        }
    }
    host.navigation_invalidate();
    true
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    (modified, backward, alt): (bool, bool, bool),
) -> Option<bool> {
    if model::shader_color(host.navigation_state()).is_some() {
        return shader_color::key(host, key, (modified, backward, alt));
    }
    if key == "Escape" && !modified && !alt && shader_range::cancel(host) {
        return Some(true);
    }
    if key == "Tab" && !modified && !alt {
        shader_range::cancel(host);
        return tab(host, backward).then_some(true);
    }
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let kind_mode = type_picker::mode(state);
    let blend_mode = blend_picker::mode(state);
    if modified && matches!(key, "z" | "Z" | "y" | "Y") {
        return None;
    }
    if kind_mode == Picker::Idle && blend_mode == BlendPicker::Idle {
        if model::kind(state) != Some(Kind::Shader) {
            return None;
        }
        let layout = keyboard_layout(state, (w, h), now)?;
        return shader_card::key(host, layout, key, modified || alt);
    }
    let layout = keyboard_layout(state, (w, h), now)?;
    let open_key =
        !modified && !alt && matches!(key, "Enter" | " " | "Space" | "ArrowUp" | "ArrowDown");
    let menu_key = key == "Escape" || !modified && !alt;
    match (kind_mode, blend_mode) {
        (_, BlendPicker::Menu { highlight, .. }) => {
            if menu_key {
                blend_picker::menu_key(state, layout, key, highlight);
            }
        }
        (_, BlendPicker::Trigger) if open_key && layout.blend_trigger().is_some() => {
            blend_picker::trigger(state, layout);
        }
        (Picker::Menu(active), _) => {
            if menu_key {
                type_picker::menu_key(state, key, active, (w, h));
            }
        }
        (Picker::Trigger, _) if open_key => {
            type_picker::trigger(state, layout);
        }
        _ => return None,
    }
    host.navigation_invalidate();
    Some(true)
}
