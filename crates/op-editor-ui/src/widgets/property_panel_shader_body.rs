//! The Shader Fill inspector. Paint and hit testing share the row geometry.

use super::property_panel_inputs::{INPUT_HEIGHT, INPUT_RADIUS, PAD_X};
use super::property_panel_sections::EditContext;
use super::property_panel_shader_model::{ShaderFillSummary, ShaderParameter, ShaderSourceChoice};
use super::text_input_backend::BaselineAdjustingBackend;
use super::{text_metrics, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout, Theme};
use jian_core::text_input::TextInputState;
use jian_widgets::components::{select_trigger::SelectTrigger, text_area::TextArea};
use op_editor_core::PropertyFocus;

const FIELD_GAP: f32 = 6.0;
const TRIGGER_H: f32 = INPUT_HEIGHT + FIELD_GAP;
const SOURCE_H: f32 = 88.0;
const SOURCE_BLOCK_H: f32 = SOURCE_H + 38.0;
const PARAM_H: f32 = INPUT_HEIGHT + 23.0;
const TEXTURE_HELP_H: f32 = 29.0;
const NOTE_H: f32 = 36.0;

pub(crate) fn body_height(shader: &ShaderFillSummary) -> f32 {
    TRIGGER_H
        + if shader.shows_source() {
            SOURCE_BLOCK_H
        } else {
            0.0
        }
        + shader.parameters.len() as f32 * PARAM_H
        + shader.parameters.iter().filter(|p| p.is_texture()).count() as f32 * TEXTURE_HELP_H
        + if shader.notice.is_some() || shader.info.is_some() {
            NOTE_H
        } else {
            0.0
        }
}

pub(crate) fn source_trigger_rect(x: f32, y: f32, width: f32) -> Rect {
    Rect::xywh(x + PAD_X, y, (width - PAD_X * 2.0).max(0.0), INPUT_HEIGHT)
}

fn source_rect(x: f32, y: f32, width: f32) -> Rect {
    let mut r = source_trigger_rect(x, y + TRIGGER_H + 17.0, width);
    r.size.y = SOURCE_H;
    r
}

fn param_input_rects(
    shader: &ShaderFillSummary,
    x: f32,
    y: f32,
    width: f32,
) -> impl Iterator<Item = Rect> + '_ {
    let mut top = y
        + TRIGGER_H
        + if shader.shows_source() {
            SOURCE_BLOCK_H
        } else {
            0.0
        };
    shader.parameters.iter().map(move |param| {
        let rect = source_trigger_rect(x, top + 17.0, width);
        top += PARAM_H
            + if param.is_texture() {
                TEXTURE_HELP_H
            } else {
                0.0
            };
        rect
    })
}

pub(crate) fn push_inputs(
    out: &mut Vec<(PropertyFocus, Rect)>,
    fill: usize,
    shader: &ShaderFillSummary,
    x: f32,
    y: f32,
    width: f32,
) {
    if shader.shows_source() {
        out.push((PropertyFocus::ShaderSource(fill), source_rect(x, y, width)));
    }
    out.extend(
        param_input_rects(shader, x, y, width)
            .enumerate()
            .map(|(row, rect)| (PropertyFocus::ShaderUniform(fill, row), rect)),
    );
}

pub(crate) fn label(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    text: &str,
    baseline: f32,
    font: f32,
    color: Color,
) {
    let fitted = text_metrics::fit_chrome(cx.backend, text, rect.size.x.max(0.0), font);
    let layout = TextLayout::single_run(&fitted, "system-ui", font, color.to_jian(), Point2D::ZERO);
    cx.backend
        .draw_text(&layout, Point2D::new(rect.origin.x, baseline));
}

pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    fill: usize,
    shader: &ShaderFillSummary,
    rect: Rect,
) {
    let (x, y, width) = (rect.origin.x, rect.origin.y, rect.size.x);
    let trigger = source_trigger_rect(x, y, width);
    let source_name = shader
        .choice
        .map_or("Unknown preset", ShaderSourceChoice::label);
    let trigger_label =
        text_metrics::fit_select_trigger_label(cx.backend, source_name, trigger, 12.0);
    let tokens = super::button::tokens_from_theme(theme);
    SelectTrigger {
        icon_paths: None,
        label: &trigger_label,
        placeholder: "",
        hovered: false,
        pressed: false,
        enabled: true,
        font_size: 12.0,
        bordered: true,
    }
    .paint(cx.backend, trigger, &tokens);
    if shader.shows_source() {
        let rect = source_rect(x, y, width);
        label(
            cx,
            rect,
            "SkSL Source",
            rect.origin.y - 4.0,
            11.0,
            theme.muted_foreground,
        );
        let focus = PropertyFocus::ShaderSource(fill);
        let inactive;
        let focused = edit.input_at(focus).is_some();
        let input = if let Some(input) = edit.input_at(focus) {
            input
        } else {
            inactive = TextInputState::with_text(shader.source.as_str());
            &inactive
        };
        cx.backend.fill_round_rect(rect, INPUT_RADIUS, theme.muted);
        if focused {
            cx.backend
                .stroke_round_rect(rect, INPUT_RADIUS, theme.primary, 1.5);
        }
        let font_size = 11.0;
        let mut backend = BaselineAdjustingBackend {
            inner: cx.backend,
            baseline_delta_y: font_size,
        };
        TextArea {
            state: input,
            placeholder: "Paste an SkSL program",
            focused,
            font_size,
            now_ms: edit.now_ms,
            pad_x: 8.0,
            max_visible_lines: 5,
        }
        .paint(&mut backend, rect, &tokens);
        label(
            cx,
            rect,
            "Enter applies · Esc cancels",
            rect.origin.y + SOURCE_H + 15.0,
            11.0,
            theme.muted_foreground,
        );
    }
    for (row, (parameter, input)) in shader
        .parameters
        .iter()
        .zip(param_input_rects(shader, x, y, width))
        .enumerate()
    {
        paint_parameter(
            cx,
            theme,
            edit,
            PropertyFocus::ShaderUniform(fill, row),
            parameter,
            input,
        );
    }
    let note_y = y + body_height(shader) - NOTE_H;
    let note_rect = source_trigger_rect(x, note_y, width);
    if let Some(notice) = &shader.notice {
        label(
            cx,
            note_rect,
            "Not applied · fill unchanged",
            note_y + 13.0,
            11.0,
            theme.destructive,
        );
        let detail = notice.message.lines().next().unwrap_or_default();
        label(cx, note_rect, detail, note_y + 28.0, 11.0, theme.foreground);
    } else if let Some([first, second]) = shader.info {
        label(
            cx,
            note_rect,
            first,
            note_y + 13.0,
            11.0,
            theme.muted_foreground,
        );
        label(
            cx,
            note_rect,
            second,
            note_y + 28.0,
            11.0,
            theme.muted_foreground,
        );
    }
}

fn paint_parameter(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    focus: PropertyFocus,
    parameter: &ShaderParameter,
    input: Rect,
) {
    let type_label = parameter.type_label();
    let type_width = text_metrics::measure_chrome(cx.backend, type_label, 11.0) + 2.0;
    let mut name_rect = input;
    name_rect.size.x = (input.size.x - type_width - 8.0).max(0.0);
    let type_rect = Rect::xywh(
        input.origin.x + input.size.x - type_width,
        input.origin.y,
        type_width,
        input.size.y,
    );
    let baseline = input.origin.y - 4.0;
    label(
        cx,
        name_rect,
        &parameter.label,
        baseline,
        11.0,
        theme.foreground,
    );
    label(
        cx,
        type_rect,
        type_label,
        baseline,
        11.0,
        theme.muted_foreground,
    );
    cx.backend.fill_round_rect(input, INPUT_RADIUS, theme.muted);
    if edit.focus == Some(focus) {
        cx.backend
            .stroke_round_rect(input, INPUT_RADIUS, theme.primary, 1.5);
    }
    let mut pad = 8.0;
    if let jian_ops_schema::style::ShaderUniformValue::Color(hex) = &parameter.value {
        if let Some(color) = super::property_panel_snapshot::color_from_hex(hex) {
            cx.backend.fill_round_rect(
                Rect::xywh(input.origin.x + 7.0, input.origin.y + 6.0, 14.0, 14.0),
                3.0,
                color,
            );
            pad = 28.0;
        }
    }
    if !edit.paint_input_view_at(cx, theme, focus, input, 12.0, pad, input.origin.y + 18.0) {
        let text_rect = Rect::xywh(
            input.origin.x + pad,
            input.origin.y,
            input.size.x - pad - 6.0,
            input.size.y,
        );
        label(
            cx,
            text_rect,
            &parameter.draft(),
            input.origin.y + 18.0,
            12.0,
            theme.foreground,
        );
    }
    if parameter.is_texture() {
        for (i, hint) in [parameter.texture_sources(), "Image: path (project assets)"]
            .into_iter()
            .enumerate()
        {
            label(
                cx,
                input,
                hint,
                input.origin.y + INPUT_HEIGHT + 12.0 * (i + 1) as f32,
                10.0,
                theme.muted_foreground,
            );
        }
    }
}

pub(crate) fn effect_body_height(effect: &super::property_panel::EffectSummary) -> f32 {
    effect.shader_inputs.len() as f32 * (PARAM_H + TEXTURE_HELP_H)
        + if effect.shader_notice.is_some() {
            NOTE_H
        } else {
            0.0
        }
}

fn effect_parameter_rect(x: f32, y: f32, w: f32, row: usize) -> Rect {
    source_trigger_rect(x, y + (PARAM_H + TEXTURE_HELP_H) * row as f32 + 17.0, w)
}

pub(crate) fn push_effect_inputs(
    out: &mut Vec<(PropertyFocus, Rect)>,
    effect: &super::property_panel::EffectSummary,
    index: usize,
    x: f32,
    y: f32,
    w: f32,
) {
    for row in 0..effect.shader_inputs.len() {
        out.push((
            PropertyFocus::ShaderEffectTexture(index, row),
            effect_parameter_rect(x, y, w, row),
        ));
    }
}

pub(crate) fn paint_effect_inputs(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    effect: &super::property_panel::EffectSummary,
    index: usize,
    rect: Rect,
) {
    let (x, y, w) = (rect.origin.x, rect.origin.y, rect.size.x);
    for (row, param) in effect.shader_inputs.iter().enumerate() {
        paint_parameter(
            cx,
            theme,
            edit,
            PropertyFocus::ShaderEffectTexture(index, row),
            param,
            effect_parameter_rect(x, y, w, row),
        );
    }
    if let Some(notice) = &effect.shader_notice {
        let y = y + effect_body_height(effect) - NOTE_H;
        let r = source_trigger_rect(x, y, w);
        label(
            cx,
            r,
            "Not applied · effect unchanged",
            y + 13.0,
            11.0,
            theme.destructive,
        );
        label(cx, r, &notice.message, y + 28.0, 11.0, theme.foreground);
    }
}
