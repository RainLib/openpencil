//! Populated Shader Effect body. Reflect in compiler order and keep draft
//! strings, authored uniforms, and rendering out of screen geometry.

use op_editor_core::inner_shadow::ShaderTextureMode as Mode;
use op_editor_core::pen_glsl::{Parameter, ParameterKind as Kind};

use super::shader_card::{self, copy};
use super::shader_geometry::{self as geometry, Body, Element, Part};
use super::shader_image::{self as image, Controls as ImageControls};
use super::shader_range::Range;
use super::{label, model, EditorState, Layout, PaintCx, PropertyFocus};
use crate::widgets::{property_panel_text_input, text_metrics};
use crate::{Color, Point2D, Rect, Theme};

const PARAMETER_TOP: f32 = 161.0;
const NOTICE_H: f32 = 36.0;
const ROW_H: f32 = 24.0;
const SCALAR_PITCH: f32 = 32.0;
const COLOR_PITCH: f32 = 52.0;
const TEXTURE_PITCH: f32 = 184.0;
const END_PAD: f32 = 5.0;
pub(super) const FONT: f32 = 11.0;
pub(super) const INSET: f32 = 8.0;
const MODES: [Mode; 3] = [Mode::Image, Mode::Background, Mode::Object];

fn pitch(kind: Kind) -> f32 {
    match kind {
        Kind::Color(_) => COLOR_PITCH,
        Kind::Texture { .. } => TEXTURE_PITCH,
        _ => SCALAR_PITCH,
    }
}

fn parameter_top(state: &EditorState) -> f32 {
    PARAMETER_TOP
        + if shader_card::notice(state).is_some() {
            NOTICE_H
        } else {
            0.0
        }
}

fn height(state: &EditorState) -> f32 {
    if shader_card::has_body(state) {
        measured_height(parameter_top(state), &model::shader_parameters(state))
    } else {
        geometry::SOURCE_HEIGHT
    }
}

pub(super) fn fit(state: &EditorState, mut layout: Layout, row: Rect) -> Layout {
    if let Some((y, height)) =
        geometry::place_vertically(row, layout.viewport.1, height(state), false)
    {
        layout.bounds.origin.y = y;
        layout.bounds.size.y = height;
    }
    layout
}

fn measured_height(start: f32, parameters: &[Parameter]) -> f32 {
    (start
        + parameters
            .iter()
            .map(|param| pitch(param.kind))
            .sum::<f32>()
        + END_PAD)
        .max(geometry::SOURCE_HEIGHT)
}

struct Row {
    parameter: Parameter,
    top: f32,
    mode: Option<Mode>,
    image: Option<ImageControls>,
}

pub(super) struct View {
    body: Body,
    rows: Vec<Row>,
    elements: Vec<Element>,
    parameter_top: Option<f32>,
}

impl View {
    pub(super) fn new(
        state: &EditorState,
        layout: Layout,
        fallback: &[Element],
        offset: f32,
    ) -> Self {
        let loaded = !layout.empty_shader && shader_card::has_body(state);
        let reflected = if loaded {
            model::shader_parameters(state)
        } else {
            Vec::new()
        };
        let top = parameter_top(state);
        let height = if loaded {
            measured_height(top, &reflected)
        } else if layout.empty_shader {
            geometry::EMPTY_HEIGHT
        } else {
            geometry::SOURCE_HEIGHT
        };
        let mut elements = if loaded {
            vec![
                Element::Source,
                Element::ChooseFile,
                Element::SourceCaption,
                Element::SourceReference,
            ]
        } else {
            fallback.to_vec()
        };
        if loaded && shader_card::notice(state).is_some() {
            elements.push(Element::SourceStatus);
        }
        let mut row_top = top;
        let rows = reflected
            .into_iter()
            .enumerate()
            .map(|(i, parameter)| {
                let mode = model::shader_texture_mode(state, i);
                let image = (mode == Some(Mode::Image)).then(|| ImageControls::new(state, i));
                let top = row_top;
                row_top += pitch(parameter.kind);
                let mut add = |part| elements.push(Element::Parameter(i, part));
                match parameter.kind {
                    Kind::Texture { .. } if mode.is_some() => {
                        add(Part::Label);
                        for mode in MODES {
                            add(Part::Mode(mode));
                        }
                        add(Part::Preview);
                        if let Some(image) = image {
                            image.add_elements(&mut add);
                        }
                    }
                    Kind::Texture { .. } => {}
                    Kind::Color(_) => {
                        elements.extend([
                            Element::Parameter(i, Part::Label),
                            Element::Swatch(i),
                            Element::Parameter(i, Part::Value),
                        ]);
                    }
                    _ => add(Part::Value),
                }
                Row {
                    parameter,
                    top,
                    mode,
                    image,
                }
            })
            .collect();
        Self {
            body: Body::new(layout.bounds, height, offset),
            rows,
            elements,
            parameter_top: loaded.then_some(top),
        }
    }

    pub(super) fn elements(&self) -> &[Element] {
        &self.elements
    }
    pub(super) fn clip(&self) -> Rect {
        self.body.clip()
    }
    pub(super) fn offset(&self) -> f32 {
        self.body.offset()
    }
    pub(super) fn max_scroll(&self) -> f32 {
        self.body.max_scroll()
    }

    pub(super) fn control(&self, element: Element) -> Rect {
        match element {
            Element::Parameter(i, part) => self.parameter_rect(&self.rows[i], part),
            Element::Swatch(i) => {
                super::shader_color::swatch(self.parameter_rect(&self.rows[i], Part::Value))
            }
            Element::SourceStatus if self.parameter_top.is_some() => self.body.row(144.0, 34.0),
            _ => self.body.control(element),
        }
    }

    pub(super) fn visible(&self, element: Element) -> Option<Rect> {
        self.body.visible_rect(self.control(element))
    }

    pub(super) fn visible_box(&self, rect: Rect) -> Option<Rect> {
        self.body.visible_rect(rect)
    }

    pub(super) fn at(&self, element: Element, point: Point2D) -> bool {
        self.visible(element)
            .is_some_and(|rect| rect.contains(point))
    }

    pub(super) fn reveal(&self, element: Element) -> f32 {
        self.body.reveal_rect(self.control(element))
    }

    pub(super) fn parameter(&self, i: usize) -> &Parameter {
        &self.rows[i].parameter
    }
    pub(super) fn mode(&self, i: usize) -> Option<Mode> {
        self.rows[i].mode
    }
    pub(super) fn divider(&self) -> Option<Rect> {
        self.parameter_top.map(|top| self.body.row(top - 9.0, 1.0))
    }

    fn parameter_rect(&self, row: &Row, part: Part) -> Rect {
        let y = row.top;
        if let Some(rect) = row.image.and_then(|image| image.rect(self.body, y, part)) {
            return rect;
        }
        let row_at = |dy, height| self.body.row(y + dy, height);
        match part {
            Part::Label => row_at(0.0, 18.0),
            Part::Value => row_at(
                if matches!(row.parameter.kind, Kind::Color(_)) {
                    20.0
                } else {
                    0.0
                },
                ROW_H,
            ),
            Part::Mode(mode) => {
                let outside = row_at(25.0, 22.0);
                let width = outside.size.x - 12.0;
                let left = outside.origin.x + 5.0;
                let (start, width) = match mode {
                    Mode::Image => (left, width * 0.29),
                    Mode::Background => (left + width * 0.29 + 1.0, width * 0.42),
                    Mode::Object => (left + width * 0.71 + 2.0, width * 0.29),
                };
                Rect::xywh(start, outside.origin.y, width, outside.size.y)
            }
            Part::Preview => inset_x(row_at(52.0, 120.0), 4.0),
            Part::ImageReference | Part::ImageChooseFile | Part::ImageLocate => {
                unreachable!("only an Image sampler lays out these controls")
            }
        }
    }
}

fn inset_x(r: Rect, pad: f32) -> Rect {
    Rect::xywh(r.origin.x + pad, r.origin.y, r.size.x - 2.0 * pad, r.size.y)
}

pub(super) fn name(parameter: &Parameter) -> &str {
    parameter
        .label
        .as_deref()
        .filter(|label| !label.trim().is_empty())
        .unwrap_or(&parameter.name)
}

pub(super) fn mode_label(state: &EditorState, mode: Mode) -> &str {
    match mode {
        Mode::Image => copy(state, "fill.image", "Image"),
        Mode::Background => copy(state, "effects.shaderTextureBackground", "Background"),
        Mode::Object => copy(state, "effects.shaderTextureObject", "Object"),
    }
}

pub(super) fn description(state: &EditorState, mode: Mode) -> &str {
    match mode {
        Mode::Image => "",
        Mode::Background => copy(
            state,
            "effects.shaderTextureBackgroundHint",
            "Samples what is rendered behind the layer.",
        ),
        Mode::Object => copy(
            state,
            "effects.shaderTextureObjectHint",
            "Samples this layer’s rendered content.",
        ),
    }
}

pub(super) fn image_reference_label(state: &EditorState) -> &str {
    copy(state, "effects.shaderTextureImagePath", "Image path or URL")
}

pub(super) fn value(state: &EditorState, i: usize) -> String {
    if matches!(state.ui.property_focus, Some(PropertyFocus::ShaderEffectParameter(effect, p)) if p == i && model::index(state) == Some(effect))
    {
        state.ui.property_input.text().to_owned()
    } else {
        slider_value(state, i).unwrap_or_default()
    }
}

fn slider_value(state: &EditorState, i: usize) -> Option<String> {
    model::shader_range_value(state, i)
        .map(|value| value.to_string())
        .or_else(|| model::shader_color_draft(state, i))
        .or_else(|| model::shader_parameter_draft(state, i))
}

pub(super) fn checked(state: &EditorState, i: usize) -> bool {
    model::shader_parameter_draft(state, i)
        .is_some_and(|text| matches!(text.as_str(), "true" | "1"))
}

pub(super) fn input_rect(view: &View, element: Element) -> Option<Rect> {
    let Element::Parameter(i, part) = element else {
        return None;
    };
    let full = view.control(element);
    match (view.parameter(i).kind, part) {
        (Kind::Boolean, _) => None,
        (_, Part::ImageReference) => Some(full),
        (Kind::Color(_), Part::Value) => Some(super::shader_color::hex_field(full)),
        (kind, Part::Value) => {
            let width = full.size.x
                * if matches!(kind, Kind::Vector(_)) {
                    0.64
                } else {
                    0.37
                };
            Some(Rect::xywh(
                full.origin.x + full.size.x - width,
                full.origin.y,
                width,
                full.size.y,
            ))
        }
        _ => None,
    }
}

fn draw_on_row(cx: &mut PaintCx<'_>, text: &str, r: Rect, color: Color, right: bool) {
    let text = text_metrics::fit_chrome(cx.backend, text, (r.size.x - 2.0 * INSET).max(0.0), FONT);
    let x = if right {
        r.origin.x + r.size.x - INSET - text_metrics::measure_chrome(cx.backend, &text, FONT)
    } else {
        r.origin.x + INSET
    };
    label(
        cx,
        &text,
        x,
        jian_widgets::centered_text_baseline_y(r, FONT),
        color,
    );
}

fn display_value(parameter: &Parameter, value: &str) -> String {
    match parameter.kind {
        Kind::Color(_) => {
            let value = value.trim_start_matches('#');
            let value = if value
                .get(6..)
                .is_some_and(|alpha| alpha.eq_ignore_ascii_case("ff"))
            {
                value.get(..6).unwrap_or(value)
            } else {
                value
            };
            value.to_ascii_uppercase()
        }
        Kind::Float | Kind::Integer => {
            let Some(number) = value.parse::<f64>().ok().filter(|v| v.is_finite()) else {
                return value.to_owned();
            };
            if let Some(range) = Range::new(parameter) {
                range.display(number)
            } else if parameter.kind == Kind::Float {
                format!("{number:.2}")
            } else {
                value.to_owned()
            }
        }
        _ => value.to_owned(),
    }
}

fn paint_boolean(cx: &mut PaintCx<'_>, r: Rect, theme: &Theme, checked: bool) {
    let pill = Rect::xywh(r.origin.x + r.size.x - 37.0, r.origin.y + 5.0, 29.0, 14.0);
    cx.backend
        .fill_round_rect(pill, 7.0, if checked { theme.primary } else { theme.input });
    let x = pill.origin.x + if checked { 16.0 } else { 2.0 };
    cx.backend.fill_round_rect(
        Rect::xywh(x, pill.origin.y + 2.0, 10.0, 10.0),
        5.0,
        if checked {
            theme.primary_foreground
        } else {
            theme.muted_foreground
        },
    );
}

fn dark_token(theme: &Theme, rgb: [u8; 3], light: Color) -> Color {
    if theme.background.r >= 0.5 {
        return light;
    }
    let [r, g, b] = rgb.map(|v| f32::from(v) / 255.0);
    Color { r, g, b, a: 1.0 }
}

pub(super) fn outline_textures(cx: &mut PaintCx<'_>, theme: &Theme, view: &View) {
    let border = dark_token(theme, [63, 63, 70], theme.border);
    for row in &view.rows {
        if row.mode.is_some() {
            let outer = view.body.row(row.top + 20.0, 156.0);
            cx.backend.stroke_round_rect(outer, 9.0, border, 1.0);
            let track = inset_x(view.body.row(row.top + 24.0, 24.0), 4.0);
            cx.backend.fill_round_rect(track, 6.0, theme.muted);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    view: &View,
    element: Element,
    r: Rect,
    focused: bool,
    now: u64,
) {
    let Element::Parameter(i, part) = element else {
        return;
    };
    let param = view.parameter(i);
    match part {
        Part::Label => {
            let text = text_metrics::fit_chrome(cx.backend, name(param), r.size.x, FONT);
            label(
                cx,
                &text,
                r.origin.x,
                r.origin.y + 11.0,
                theme.muted_foreground,
            );
        }
        Part::Mode(mode) => {
            let active = view.mode(i) == Some(mode);
            if active {
                cx.backend
                    .fill_round_rect(r, 5.0, dark_token(theme, [78, 78, 81], theme.accent));
            }
            shader_card::centered(
                cx,
                mode_label(state, mode),
                r,
                FONT,
                if active {
                    theme.foreground
                } else {
                    theme.muted_foreground
                },
            );
        }
        Part::Preview if view.mode(i) == Some(Mode::Image) => {
            image::paint_preview(cx, state, theme, r, i)
        }
        Part::ImageChooseFile | Part::ImageLocate => {
            image::paint_icon(cx, state, theme, r, element)
        }
        Part::Preview => {
            cx.backend.stroke_round_rect(
                r,
                6.0,
                dark_token(theme, [63, 63, 70], theme.border),
                1.0,
            );
            if let Some(mode) = view.mode(i) {
                shader_card::wrap(
                    cx,
                    description(state, mode),
                    Rect::xywh(r.origin.x + 13.0, r.origin.y + 38.0, r.size.x - 26.0, 52.0),
                    theme.muted_foreground,
                );
            }
        }
        Part::Value | Part::ImageReference => {
            let draft = value(state, i);
            let rate = Range::new(param).and_then(|range| {
                let n: f64 = slider_value(state, i)?.parse().ok()?;
                n.is_finite().then(|| range.fraction(n))
            });
            cx.backend.fill_round_rect(
                r,
                6.0,
                if rate.is_some() {
                    dark_token(theme, [20, 20, 20], theme.background)
                } else {
                    theme.muted
                },
            );
            if let Some(rate) = rate.filter(|rate| *rate > 0.0) {
                let width = r.size.x * rate;
                cx.backend.fill_round_rect(
                    Rect::xywh(r.origin.x, r.origin.y, width, r.size.y),
                    (width * 0.5).min(6.0),
                    theme.muted,
                );
            }
            if let Kind::Boolean = param.kind {
                let caption = Rect::xywh(r.origin.x, r.origin.y, r.size.x - 39.0, r.size.y);
                draw_on_row(cx, name(param), caption, theme.foreground, false);
                paint_boolean(cx, r, theme, checked(state, i));
                return;
            }
            let Some(field) = input_rect(view, element) else {
                return;
            };
            if matches!(param.kind, Kind::Color(_)) {
                let swatch = super::shader_color::swatch(r);
                if let Some(color) = slider_value(state, i)
                    .as_deref()
                    .and_then(crate::util::parse_hex_color)
                {
                    cx.backend.fill_round_rect(swatch, 4.0, color);
                }
                if shader_card::focused(state, Element::Swatch(i))
                    && model::shader_color(state).is_none()
                {
                    crate::workspace_accessibility::paint_focus(cx.backend, swatch, 4.0, theme);
                }
            } else if part == Part::Value {
                let caption = Rect::xywh(
                    r.origin.x,
                    r.origin.y,
                    field.origin.x - r.origin.x,
                    r.size.y,
                );
                draw_on_row(cx, name(param), caption, theme.foreground, false);
            }
            if focused {
                property_panel_text_input::paint_text_input_view(
                    cx,
                    theme,
                    &state.ui.property_input,
                    field,
                    FONT,
                    INSET,
                    jian_widgets::centered_text_baseline_y(r, FONT),
                    now,
                    if part == Part::ImageReference {
                        image_reference_label(state)
                    } else {
                        ""
                    },
                    true,
                );
            } else {
                let typed = part == Part::ImageReference && draft.is_empty();
                let display = if typed {
                    image_reference_label(state).to_owned()
                } else {
                    display_value(param, &draft)
                };
                draw_on_row(
                    cx,
                    &display,
                    field,
                    if typed {
                        theme.muted_foreground
                    } else {
                        theme.foreground
                    },
                    !matches!(param.kind, Kind::Color(_) | Kind::Texture { .. }),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reflected_ascii_pitches_match_the_742px_witness() {
        let scalar = Kind::Float;
        let mut kinds = vec![Kind::Texture {
            default: op_editor_core::pen_glsl::TextureDefault::Backdrop,
        }];
        kinds.extend([scalar; 7]);
        kinds.extend([Kind::Color(4); 2]);
        kinds.extend([scalar; 2]);
        let params: Vec<_> = kinds
            .into_iter()
            .map(|kind| Parameter {
                name: String::new(),
                slot: String::new(),
                kind,
                label: None,
                default: None,
                range: None,
            })
            .collect();
        assert_eq!(measured_height(PARAMETER_TOP, &params), 742.0);
        assert_eq!(PARAMETER_TOP + pitch(params[0].kind), 345.0);
    }
}
