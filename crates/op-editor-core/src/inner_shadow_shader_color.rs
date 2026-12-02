//! Scoped Shader Effect swatch session. Geometry and keyboard belong to the card.

use crate::primary_gradient::{self as colors, GradientField, StopColorFormat};
use crate::ui_draft::ColorPickerDrag;
use crate::{hsv_to_rgb, rgb_to_hsv, PropertyFocus};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::parameters::{parameter, set_parameter_value, shader_parameter_draft};
use super::range::{parameter_preview, shader_range_preview, ShaderParameterPreview};
use super::{index, live_owner, EditorState, ParameterKind, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderColorFocus {
    Pipette,
    Format,
    Plane,
    Hue,
    Input(usize),
}

#[derive(Debug, Clone)]
pub struct ShaderColorPicker {
    pub session: usize,
    pub parameter: usize,
    name: String,
    pub format: StopColorFormat,
    pub focus: ShaderColorFocus,
    pub menu: Option<StopColorFormat>,
    pub hsv: [f32; 3],
    drag: Option<(ColorPickerDrag, [f32; 3])>,
}

impl ShaderColorPicker {
    pub fn fields(&self) -> impl Iterator<Item = GradientField> {
        // This swatch has no fourth field or alpha rail, even for a vec4.
        self.format.fields(self.parameter).take(3)
    }
}

pub fn shader_color(state: &EditorState) -> Option<&ShaderColorPicker> {
    let picker = live_owner(state)?.shader_picker.color.as_ref()?;
    let parameter = parameter(state, picker.parameter)?;
    (picker.name == parameter.name && matches!(parameter.kind, ParameterKind::Color(_)))
        .then_some(picker)
}

pub fn shader_color_mut(state: &mut EditorState) -> Option<&mut ShaderColorPicker> {
    shader_color(state)?;
    state
        .ui
        .inner_shadow_inspector
        .as_mut()?
        .shader_picker
        .color
        .as_mut()
}

pub fn open_shader_color(state: &mut EditorState, row: usize) -> bool {
    static NEXT_SESSION: AtomicUsize = AtomicUsize::new(0);
    let Some(param) = parameter(state, row).filter(|p| matches!(p.kind, ParameterKind::Color(_)))
    else {
        return false;
    };
    let Some(color) = shader_parameter_draft(state, row) else {
        return false;
    };
    let picker = ShaderColorPicker {
        session: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
        parameter: row,
        name: param.name.clone(),
        format: StopColorFormat::Rgba,
        focus: ShaderColorFocus::Pipette,
        menu: None,
        hsv: to_hsv(colors::rgba(&color)),
        drag: None,
    };
    state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker
        .color = Some(picker);
    true
}

pub fn close_shader_color(state: &mut EditorState) -> bool {
    let closed = state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .is_some_and(|owner| {
            let closed = owner.shader_picker.color.take().is_some();
            if closed {
                owner.shader_picker.focus = None;
            }
            closed
        });
    if closed
        && matches!(
            state.ui.property_focus,
            Some(PropertyFocus::ShaderEffectColor(..))
        )
    {
        crate::host_escape_transitions::escape_property_focus(state);
    }
    closed
}

fn authored(state: &EditorState, row: usize) -> Option<[u8; 4]> {
    Some(colors::rgba(&shader_parameter_draft(state, row)?))
}

fn to_hsv(bytes: [u8; 4]) -> [f32; 3] {
    let [r, g, b, _] = bytes.map(|v| f32::from(v) / 255.0);
    let (h, s, v) = rgb_to_hsv((r, g, b));
    [h, s, v]
}

fn from_hsv([h, s, v]: [f32; 3], alpha: u8) -> [u8; 4] {
    let (r, g, b) = hsv_to_rgb(h, s, v);
    let [r, g, b] = [r, g, b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    [r, g, b, alpha]
}

pub fn shader_color_field_value(state: &EditorState, field: GradientField) -> Option<String> {
    let picker = shader_color(state)?;
    if !picker.fields().any(|f| f == field) {
        return None;
    }
    let bytes = draft(state, picker.parameter).or_else(|| authored(state, picker.parameter))?;
    Some(colors::color_value(field, bytes))
}

pub fn set_shader_color_field(
    state: &mut EditorState,
    effect: usize,
    field: GradientField,
    input: &str,
) -> bool {
    let Some(picker) = shader_color(state) else {
        return false;
    };
    if index(state) != Some(effect) || !picker.fields().any(|f| f == field) {
        return false;
    }
    let Some(before) = authored(state, picker.parameter) else {
        return false;
    };
    let Some(mut after) = colors::edit_color(field, before, input.trim()) else {
        return false;
    };
    let mut hsv = to_hsv(after);
    if before != after
        && matches!(
            field,
            GradientField::Red(_) | GradientField::Green(_) | GradientField::Blue(_)
        )
    {
        // R204 reads #1ff8ff after replacing red with 30 on #57f7ff.
        // Whole-degree/percent HSV yields that readback without a channel exception.
        hsv = [
            hsv[0].round(),
            (hsv[1] * 100.0).round() / 100.0,
            (hsv[2] * 100.0).round() / 100.0,
        ];
        after = from_hsv(hsv, before[3]);
    }
    write(state, before, after, hsv)
}

fn write(state: &mut EditorState, before: [u8; 4], after: [u8; 4], hsv: [f32; 3]) -> bool {
    let Some(mut session) = shader_color(state).cloned() else {
        return false;
    };
    if before == after
        || !set_parameter_value(state, session.parameter, Value::Color(colors::hex(after)))
    {
        return false;
    }
    // The history write rebinds the card. Keep this one panel open on that
    // checked edge, while older revision-scoped AX controls are retired.
    session.hsv = hsv;
    session.drag = None;
    state
        .ui
        .inner_shadow_inspector
        .as_mut()
        .unwrap()
        .shader_picker
        .color = Some(session);
    true
}

pub fn shader_color_dragging(state: &EditorState) -> Option<ColorPickerDrag> {
    shader_color(state)?.drag.map(|(kind, _)| kind)
}

pub fn shader_control_dragging(state: &EditorState) -> bool {
    shader_color_dragging(state).is_some() || super::range::shader_range_track(state).is_some()
}

pub fn move_shader_color(state: &mut EditorState, drag: ColorPickerDrag, x: f32, y: f32) -> bool {
    if !x.is_finite() || !y.is_finite() {
        return false;
    }
    let Some(picker) = shader_color_mut(state) else {
        return false;
    };
    if picker.drag.is_some_and(|(active, _)| active != drag) {
        return false;
    }
    let began = picker.drag.is_none();
    picker.drag.get_or_insert((drag, picker.hsv));
    let [h, s, v] = picker.hsv;
    let next = match drag {
        ColorPickerDrag::SvBox => [h, x.clamp(0.0, 1.0), 1.0 - y.clamp(0.0, 1.0)],
        ColorPickerDrag::HueSlider => [360.0 * x.clamp(0.0, 1.0), s, v],
    };
    picker.hsv = next;
    began || next != [h, s, v]
}

pub fn finish_shader_color(state: &mut EditorState) -> bool {
    let Some(picker) = shader_color_mut(state) else {
        return false;
    };
    if picker.drag.take().is_none() {
        return false;
    }
    let (row, hsv) = (picker.parameter, picker.hsv);
    if let Some(before) = authored(state, row) {
        write(state, before, from_hsv(hsv, before[3]), hsv);
    }
    true
}

pub fn cancel_shader_color_drag(state: &mut EditorState) -> bool {
    let Some(picker) = shader_color_mut(state) else {
        return false;
    };
    let Some((_, before)) = picker.drag.take() else {
        return false;
    };
    picker.hsv = before;
    true
}

fn draft(state: &EditorState, row: usize) -> Option<[u8; 4]> {
    let picker = shader_color(state)?;
    picker.drag?;
    if picker.parameter != row {
        return None;
    }
    Some(from_hsv(picker.hsv, authored(state, row)?[3]))
}

pub fn shader_color_draft(state: &EditorState, row: usize) -> Option<String> {
    draft(state, row).map(colors::hex)
}

pub fn shader_control_preview(state: &EditorState) -> Option<ShaderParameterPreview> {
    shader_range_preview(state).or_else(|| {
        let row = shader_color(state)?.parameter;
        let before = authored(state, row)?;
        let after = draft(state, row)?;
        (after != before)
            .then(|| parameter_preview(state, row, Value::Color(colors::hex(after))))?
    })
}
