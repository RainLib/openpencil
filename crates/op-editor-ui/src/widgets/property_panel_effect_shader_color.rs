//! Physical layout and input ownership of the swatch-owned Shader color editor.

use op_editor_core::inner_shadow::{ShaderColorFocus as Focus, ShaderColorPicker};
use op_editor_core::primary_gradient::{GradientField, StopColorFormat as Format};
use op_editor_core::ui_draft::ColorPickerDrag as Drag;

use super::shader_geometry::Element;
use super::{
    model, shader_card, shader_layout_at, shader_loaded, shader_range, EditorState, Layout,
    NavigationHost, Point2D, PropertyFocus, Rect,
};
use crate::widgets::{property_panel_commit, text_input};

#[path = "property_panel_effect_shader_color_paint.rs"]
mod paint;
pub(super) use paint::draw;
#[path = "property_panel_effect_shader_color_accessibility.rs"]
pub(crate) mod accessibility;

const W: f32 = 226.0;
const H: f32 = 298.0;
const SAFE: f32 = 8.0;

pub(super) fn swatch(row: Rect) -> Rect {
    Rect::xywh(row.origin.x + 4.0, row.origin.y + 4.0, 16.0, 16.0)
}

pub(super) fn hex_field(row: Rect) -> Rect {
    Rect::xywh(
        row.origin.x + 16.0,
        row.origin.y,
        row.size.x - 16.0,
        row.size.y,
    )
}

#[derive(Clone, Copy)]
pub(super) struct Popup {
    pub(super) frame: Rect,
    scale: f32,
    viewport: (f32, f32),
}

impl Popup {
    pub(super) fn at(swatch: Rect, viewport: (f32, f32)) -> Option<Self> {
        let (w, h) = viewport;
        let scale = ((w - 2.0 * SAFE) / W).min((h - 2.0 * SAFE) / H).min(1.0);
        if scale <= 0.0 {
            return None;
        }
        let (width, height) = (W * scale, H * scale);
        let x = (swatch.origin.x + 8.0 - width / 2.0).clamp(SAFE, (w - width - SAFE).max(SAFE));
        let y = (swatch.origin.y - 4.0 - height).clamp(SAFE, (h - height - SAFE).max(SAFE));
        Some(Self {
            frame: Rect::xywh(x, y, width, height),
            scale,
            viewport,
        })
    }

    fn r(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let k = self.scale;
        Rect::xywh(
            self.frame.origin.x + x * k,
            self.frame.origin.y + y * k,
            w * k,
            h * k,
        )
    }

    pub(super) fn control(self, focus: Focus, format: Format) -> Rect {
        match focus {
            Focus::Plane => self.r(13.0, 13.0, 200.0, 178.0),
            Focus::Hue => self.r(13.0, 197.0, 200.0, 16.0),
            Focus::Pipette => self.r(13.0, 225.0, 24.0, 24.0),
            Focus::Format => self.r(43.0, 225.0, 60.0, 24.0),
            Focus::Input(i) => {
                let w = match format {
                    Format::Rgba | Format::Hsl => (200.0 - 12.0) / 3.0,
                    _ => 200.0,
                };
                self.r(13.0 + i as f32 * (w + 6.0), 261.0, w, 24.0)
            }
        }
    }

    pub(super) fn menu(self) -> Rect {
        let [w, h] = [126.0 * self.scale, 120.0 * self.scale];
        let x = (self.frame.origin.x + 39.0 * self.scale)
            .clamp(SAFE, (self.viewport.0 - w - SAFE).max(SAFE));
        let y = (self.frame.origin.y + 220.0 * self.scale)
            .clamp(SAFE, (self.viewport.1 - h - SAFE).max(SAFE));
        Rect::xywh(x, y, w, h)
    }

    pub(super) fn option(self, i: usize) -> Rect {
        let r = self.menu();
        let k = self.scale;
        Rect::xywh(
            r.origin.x + 4.0 * k,
            r.origin.y + (4.0 + 28.0 * i as f32) * k,
            118.0 * k,
            28.0 * k,
        )
    }
}

pub(super) fn for_card(
    state: &EditorState,
    layout: Layout,
    view: &shader_loaded::View,
) -> Option<Popup> {
    let trigger = Element::Swatch(model::shader_color(state)?.parameter);
    if !view.elements().contains(&trigger) {
        return None;
    }
    view.visible(trigger)?;
    Popup::at(view.control(trigger), layout.viewport)
}

fn at(state: &EditorState, size: (f32, f32), now: u64) -> Option<Popup> {
    model::shader_color(state)?;
    let layout = shader_layout_at(state, size, now)?;
    for_card(state, layout, &shader_card::body(state, layout))
}

fn contains(popup: Popup, picker: &ShaderColorPicker, point: Point2D) -> bool {
    popup.frame.contains(point) || picker.menu.is_some() && popup.menu().contains(point)
}

pub fn covers(state: &EditorState, size: (f32, f32), point: Point2D, now: u64) -> bool {
    model::shader_color(state)
        .zip(at(state, size, now))
        .is_some_and(|(picker, popup)| contains(popup, picker, point))
}

pub(super) fn ime_rect(state: &EditorState, layout: Layout) -> Option<Rect> {
    let picker = model::shader_color(state)?;
    let Focus::Input(i) = picker.focus else {
        return None;
    };
    field_focused(state, picker.fields().nth(i)?).then_some(())?;
    let popup = for_card(state, layout, &shader_card::body(state, layout))?;
    let r = popup.control(Focus::Input(i), picker.format);
    Some(Rect::xywh(
        r.origin.x + 8.0 * popup.scale,
        r.origin.y,
        1.5,
        r.size.y,
    ))
}

pub(super) fn open(state: &mut EditorState, row: usize) {
    state.close_color_picker();
    model::open_shader_color(state, row);
}

fn close(state: &mut EditorState) -> bool {
    model::close_shader_color(state)
}

pub(super) fn field_focused(state: &EditorState, field: GradientField) -> bool {
    matches!(state.ui.property_focus, Some(PropertyFocus::ShaderEffectColor(effect, which))
        if which == field && model::index(state) == Some(effect))
}

fn commit_channel(state: &mut EditorState) {
    if matches!(
        state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectColor(..))
    ) {
        property_panel_commit::commit_property_focus(state, |_| Ok(()));
    }
}

fn focus(state: &mut EditorState, target: Focus, now: u64) -> bool {
    let Some(picker) = model::shader_color(state) else {
        return false;
    };
    let field = match target {
        Focus::Input(i) => {
            let Some(field) = picker.fields().nth(i) else {
                return false;
            };
            if field_focused(state, field) {
                return true;
            }
            Some(field)
        }
        _ => None,
    };
    commit_channel(state);
    let Some(picker) = model::shader_color_mut(state) else {
        return false;
    };
    picker.focus = target;
    if let Some(field) = field {
        let Some(value) = model::shader_color_field_value(state, field) else {
            return false;
        };
        let Some(effect) = model::index(state) else {
            return false;
        };
        property_panel_commit::seed_workspace_input(
            state,
            PropertyFocus::ShaderEffectColor(effect, field),
            value,
            now,
        );
        state.ui.property_input.select_all();
        state.ui.property_draft_select_all = true;
    }
    true
}

fn set_format(state: &mut EditorState, format: Format) {
    commit_channel(state);
    if let Some(picker) = model::shader_color_mut(state) {
        picker.format = format;
        picker.menu = None;
        picker.focus = Focus::Format;
    }
}

fn toggle_format(state: &mut EditorState, now: u64) {
    if focus(state, Focus::Format, now) {
        if let Some(picker) = model::shader_color_mut(state) {
            picker.menu = picker.menu.is_none().then_some(picker.format);
        }
    }
}

fn picker_point(state: &mut EditorState, popup: Popup, drag: Drag, point: Point2D) -> bool {
    let Some(picker) = model::shader_color(state) else {
        return false;
    };
    let f = if drag == Drag::SvBox {
        Focus::Plane
    } else {
        Focus::Hue
    };
    let r = popup.control(f, picker.format);
    model::move_shader_color(
        state,
        drag,
        (point.x - r.origin.x) / r.size.x,
        (point.y - r.origin.y) / r.size.y,
    )
}

pub(super) fn press(state: &mut EditorState, size: (f32, f32), point: Point2D, now: u64) -> bool {
    let Some(picker) = model::shader_color(state) else {
        return false;
    };
    let Some(popup) = at(state, size, now) else {
        return close(state);
    };
    // End a prior captured gesture before accepting another primary press.
    let (format, menu, count) = (picker.format, picker.menu, picker.fields().count());
    model::finish_shader_color(state);
    if menu.is_some() && popup.menu().contains(point) {
        if let Some((_, next)) = Format::ALL
            .into_iter()
            .enumerate()
            .find(|(i, _)| popup.option(*i).contains(point))
        {
            set_format(state, next);
        }
        return true;
    }
    if !popup.frame.contains(point) {
        commit_channel(state);
        return close(state);
    }
    if popup.control(Focus::Format, format).contains(point) {
        toggle_format(state, now);
        return true;
    }
    if let Some(picker) = model::shader_color_mut(state) {
        picker.menu = None;
    }
    for (region, drag) in [(Focus::Plane, Drag::SvBox), (Focus::Hue, Drag::HueSlider)] {
        if popup.control(region, format).contains(point) {
            focus(state, region, now);
            picker_point(state, popup, drag, point);
            return true;
        }
    }
    for i in 0..count {
        let target = Focus::Input(i);
        let r = popup.control(target, format);
        if r.contains(point) {
            let repeated = model::shader_color(state)
                .and_then(|p| p.fields().nth(i))
                .is_some_and(|f| field_focused(state, f));
            focus(state, target, now);
            if repeated {
                if let Some(byte) = text_input::single_line_byte_offset_at(
                    &state.ui.property_input,
                    r,
                    point,
                    11.0 * popup.scale,
                    8.0 * popup.scale,
                ) {
                    state.ui.property_input.set_caret(byte, now);
                    op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(
                        state, false, now,
                    );
                }
            }
            return true;
        }
    }
    if popup.control(Focus::Pipette, format).contains(point) {
        focus(state, Focus::Pipette, now);
    }
    true
}

pub(super) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    (modified, backward, alt): (bool, bool, bool),
) -> Option<bool> {
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let picker = model::shader_color(state)?;
    let (active, menu, count, hsv) = (
        picker.focus,
        picker.menu,
        picker.fields().count(),
        picker.hsv,
    );
    let editing = matches!(
        state.ui.property_focus,
        Some(PropertyFocus::ShaderEffectColor(..))
    );
    if modified || alt {
        return None;
    }
    let activate = matches!(key, "Enter" | " " | "Space");
    match key {
        "Escape" => {
            close(state);
        }
        "Tab" => {
            if let Some(picker) = model::shader_color_mut(state) {
                picker.menu = None;
            }
            let order = [Focus::Pipette, Focus::Format]
                .into_iter()
                .chain((0..count).map(Focus::Input))
                .chain([Focus::Plane, Focus::Hue])
                .collect::<Vec<_>>();
            let i = order.iter().position(|&f| f == active).unwrap_or(0);
            focus(
                state,
                order[(i + if backward { order.len() - 1 } else { 1 }) % order.len()],
                now,
            );
        }
        "ArrowUp" | "ArrowDown" if active == Focus::Format => {
            let picker = model::shader_color_mut(state)?;
            let current = Format::ALL
                .iter()
                .position(|f| Some(*f) == menu)
                .unwrap_or(picker.format as usize);
            picker.menu = Some(Format::ALL[(current + if key == "ArrowUp" { 3 } else { 1 }) % 4]);
        }
        _ if active == Focus::Format && activate => {
            if let Some(format) = menu {
                set_format(state, format);
            } else {
                toggle_format(state, now);
            }
        }
        "Enter" if editing => commit_channel(state),
        _ if editing => return None,
        _ if matches!(active, Focus::Input(_)) && activate => {
            focus(state, active, now);
        }
        "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown"
            if matches!(active, Focus::Plane | Focus::Hue) =>
        {
            let step = if matches!(key, "ArrowLeft" | "ArrowDown") {
                -1.0
            } else {
                1.0
            };
            if active == Focus::Hue {
                model::move_shader_color(
                    state,
                    Drag::HueSlider,
                    (hsv[0] + step).rem_euclid(360.0) / 360.0,
                    0.0,
                );
            } else {
                let horizontal = matches!(key, "ArrowLeft" | "ArrowRight");
                let x = hsv[1] + if horizontal { step / 100.0 } else { 0.0 };
                let y = 1.0 - hsv[2] - if horizontal { 0.0 } else { step / 100.0 };
                model::move_shader_color(state, Drag::SvBox, x, y);
            }
            model::finish_shader_color(state);
        }
        _ => return Some(true),
    }
    host.navigation_invalidate();
    Some(true)
}

pub fn move_shader_gesture(
    host: &mut (impl NavigationHost + ?Sized),
    point: Point2D,
) -> Option<bool> {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let Some(drag) = model::shader_color_dragging(state) else {
        return shader_range::moved(host, point.x);
    };
    let changed = if let Some(popup) = at(state, (w, h), now) {
        picker_point(state, popup, drag, point)
    } else {
        model::cancel_shader_color_drag(state)
    };
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}

pub fn finish_shader_gesture(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    if model::finish_shader_color(host.navigation_state()) {
        host.navigation_invalidate();
        true
    } else {
        shader_range::finish(host)
    }
}

pub fn cancel_shader_gesture(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    if model::cancel_shader_color_drag(host.navigation_state()) {
        host.navigation_invalidate();
        true
    } else {
        shader_range::cancel(host)
    }
}
