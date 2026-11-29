//! Inline Stroke Inspector for one authored Path.

use super::{mixed_stroke_edges as edges, shape_paint as paint, shape_style, PropertyPanel};
use crate::util::{color_to_hex, format_panel_number_roundtrip as number, parse_hex_color};
use crate::widgets::{
    icons::Icon,
    property_panel_inputs::{
        color_swatch_action_width, paint_section_divider, paint_section_label,
        COLOR_VARIABLE_BUTTON_W, COLOR_VARIABLE_GAP, INPUT_RADIUS, PAD_X, SECTION_GAP,
        SECTION_HEADER_HEIGHT,
    },
    property_panel_sections::EditContext,
    PaintCx, PropertyPanelAction as A,
};
use crate::{Color, Point2D, Rect};
use edges::Edge;
use jian_ops_schema::{
    node::PenNode,
    style::{StrokeAlign, StrokeJoin, StrokeThickness},
};
use op_editor_core::{
    path_stroke::{self as model, Edit, Interval, PaintEdit, Style},
    ColorTarget, EditorState, PropertyFocus as F, PropertyTab,
};

#[path = "path_stroke_accessibility.rs"]
pub(crate) mod accessibility;
#[cfg(test)]
#[path = "path_stroke_tests.rs"]
mod tests;

const HEIGHT: f32 = 24.0;
const PAINT_PITCH: f32 = HEIGHT + 4.0;
const PITCH: f32 = 46.0;
const COLUMN_GAP: f32 = 6.0;
const TRAILING_RAIL: f32 = 26.0;
const OPACITY_WIDTH: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Add,
    Remove,
    ToggleVisibility,
    RemovePaint(usize),
    TogglePaintVisibility(usize),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Visibility {
    pub(super) style: Option<Style>,
    pub(crate) editable: bool,
    opacity: bool,
    eye: bool,
    add_paint: bool,
    stacked_paints: usize,
}

pub(crate) struct Profile {
    pub(crate) layout: Visibility,
    weight: f32,
    values: Vec<f32>,
    opacity: Option<f32>,
    hidden: bool,
    paints: Vec<PaintRow>,
    position: usize,
    join: usize,
    cap: usize,
}

struct PaintRow {
    color: Color,
    opacity: f32,
}

fn workspace(state: &EditorState) -> bool {
    state.selection_count() == 1
        && state.editor_ui.effective_property_tab() == PropertyTab::Design
        && !state.editor_ui.preserve_authored_geometry
        && crate::widgets::editor_workspace::active(state)
}

pub(super) fn attach(panel: &mut PropertyPanel, state: &EditorState, node: &PenNode) {
    if !workspace(state) || panel.snapshot.is_instance {
        return;
    }
    let Some(path) = model::authorable_path(node) else {
        return;
    };
    let stroke = path.stroke.as_ref();
    let paint = stroke.and_then(model::solid_paint);
    let alpha = paint.and_then(model::literal_rgba).map(|rgba| rgba[3]);
    let literal = stroke.and_then(model::literal_normal_paints);
    let paints: Vec<_> = literal
        .filter(|fills| fills.len() > 1)
        .into_iter()
        .flatten()
        .filter_map(model::literal_normal_paint)
        .map(|(body, rgba)| {
            let [r, g, b, a] = op_util::hex_color::rgba8_to_f32(rgba);
            PaintRow {
                color: Color { r, g, b, a },
                opacity: body.opacity.unwrap_or(1.0),
            }
        })
        .collect();
    let editable = edges::allowed(state) && state.is_editable(&state.selection.anchor);
    panel.path_stroke = Some(Profile {
        layout: Visibility {
            style: stroke.map(Style::of),
            editable,
            opacity: paint.is_some() || !paints.is_empty(),
            eye: if paints.is_empty() {
                matches!(alpha, Some(0 | 255))
            } else {
                // Do not offer an eye that would lose a partial colour alpha.
                paints
                    .iter()
                    .all(|row| row.color.a == 0.0 || row.color.a == 1.0)
            },
            add_paint: literal.is_some(),
            stacked_paints: paints.len(),
        },
        weight: stroke
            .and_then(|s| match s.thickness {
                StrokeThickness::Uniform(v) => Some(v),
                _ => None,
            })
            .unwrap_or_default(),
        values: stroke
            .and_then(|s| s.dash_pattern.clone())
            .unwrap_or_default(),
        opacity: paint.map(|p| p.opacity.unwrap_or(1.0)),
        hidden: alpha == Some(0),
        paints,
        position: match stroke.and_then(|s| s.align.as_ref()) {
            Some(StrokeAlign::Inside) => 1,
            Some(StrokeAlign::Outside) => 2,
            _ => 0,
        },
        join: match stroke.and_then(|s| s.join.as_ref()) {
            Some(StrokeJoin::Miter) => 0,
            Some(StrokeJoin::Bevel) => 2,
            // The existing path renderer defaults to Round in both backends.
            _ => 1,
        },
        cap: stroke
            .and_then(|s| s.cap.as_ref())
            .map_or(1, edges::cap_index),
    });
    panel.stroke_mode_popover_open = false;
    panel.stroke_edges_enabled = editable && stroke.is_some();
    if panel.stroke_edges_enabled {
        panel.stroke_edge_focus = edges::current_focus(state);
    }
}

impl Profile {
    pub(super) fn selection(&self, edge: Edge) -> Option<usize> {
        let style = self.layout.style?;
        Some(match edge {
            Edge::Position => self.position,
            Edge::Join => self.join,
            Edge::Cap => self.cap,
            Edge::Style => match style {
                Style::Solid => 0,
                Style::Dashed => 1,
                Style::Custom => 2,
            },
            Edge::EffectsAdd => return None,
        })
    }

    pub(crate) fn initial(&self, field: F) -> Option<String> {
        Some(match field {
            F::StrokeWidth => number(self.weight),
            F::StrokeOpacity => number(self.opacity? * 100.0),
            F::StrokePaintOpacity(index) => number(self.paints.get(index)?.opacity * 100.0),
            F::StrokePaintHex(index) => color_to_hex(self.paints.get(index)?.color).split_off(1),
            F::StrokeDash => number(*self.values.first()?),
            F::StrokeGap => number(*self.values.get(1)?),
            F::StrokePattern => self
                .values
                .iter()
                .copied()
                .map(number)
                .collect::<Vec<_>>()
                .join(", "),
            _ => return None,
        })
    }

    fn paint_hidden(&self, index: usize) -> bool {
        self.paints
            .get(index)
            .map_or(self.hidden, |row| row.color.a == 0.0)
    }
}

pub(crate) fn owns_field(field: F) -> bool {
    matches!(
        field,
        F::StrokeHex
            | F::StrokeOpacity
            | F::StrokePaintHex(_)
            | F::StrokePaintOpacity(_)
            | F::StrokeWidth
            | F::StrokeDash
            | F::StrokeGap
            | F::StrokePattern
    )
}

pub(crate) fn select_all(state: &EditorState, field: F) -> bool {
    owns_field(field)
        && workspace(state)
        && state
            .selected_node()
            .and_then(model::authorable_path)
            .is_some_and(|path| path.stroke.is_some())
}

pub(crate) fn commit_draft(state: &mut EditorState, field: F, draft: &str) -> bool {
    if !select_all(state, field) || field == F::StrokeHex {
        return false;
    }
    let value = || draft.trim().parse::<f32>().ok();
    let change = match field {
        F::StrokeWidth => value().map(Edit::Weight),
        F::StrokeOpacity => value().map(|value| Edit::Opacity(value / 100.0)),
        F::StrokePaintOpacity(index) => {
            value().map(|value| Edit::Paint(index, PaintEdit::Opacity(value / 100.0)))
        }
        F::StrokePaintHex(index) => parse_hex_color(draft.trim())
            .map(|color| Edit::Paint(index, PaintEdit::Color(color_to_hex(color)))),
        F::StrokeDash => value().map(|value| Edit::Interval(Interval::Dash, value)),
        F::StrokeGap => value().map(|value| Edit::Interval(Interval::Gap, value)),
        F::StrokePattern => model::parse_pattern(draft).map(Edit::Pattern),
        _ => return false,
    };
    if let Some(change) = change {
        state.edit_selected_path_stroke(change);
    }
    true
}

pub(crate) fn apply(state: &mut EditorState, button: Button) {
    if workspace(state) {
        state.edit_selected_path_stroke(match button {
            Button::Add => Edit::Add,
            Button::Remove => Edit::Remove,
            Button::ToggleVisibility => Edit::ToggleVisibility,
            Button::RemovePaint(index) => Edit::Paint(index, PaintEdit::Remove),
            Button::TogglePaintVisibility(index) => Edit::Paint(index, PaintEdit::ToggleVisibility),
        });
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    panel: Rect,
    top: f32,
    visible: Visibility,
}

impl Layout {
    pub(crate) fn new(panel: Rect, heading: f32, visible: Visibility) -> Self {
        Self {
            panel,
            top: heading + SECTION_HEADER_HEIGHT,
            visible,
        }
    }

    /// Recover this section from the shared input walker after preceding
    /// sections and scroll have been applied.
    pub(super) fn for_panel(panel: &PropertyPanel, content: Rect) -> Option<Self> {
        let visible = panel.visible_sections();
        let profile = visible.path_stroke?;
        let weight = super::super::property_panel_layout::editable_input_rects_with_interactions(
            content,
            visible,
            &panel.snapshot.fills,
            &panel.snapshot.effects,
            &panel.snapshot.interactions,
        )
        .into_iter()
        .find_map(|(field, rect)| (field == F::StrokeWidth).then_some(rect))?;
        Some(Self {
            panel: content,
            top: weight.origin.y - PITCH - Self::paint_delta(profile),
            visible: profile,
        })
    }

    fn paint_delta(visible: Visibility) -> f32 {
        visible.stacked_paints.saturating_sub(1) as f32 * PAINT_PITCH
    }

    fn paint_fields(self, index: usize) -> (F, F) {
        if self.visible.stacked_paints == 0 {
            (F::StrokeHex, F::StrokeOpacity)
        } else {
            (F::StrokePaintHex(index), F::StrokePaintOpacity(index))
        }
    }

    fn paint_buttons(self, index: usize) -> (Button, Button) {
        if self.visible.stacked_paints == 0 {
            (Button::Remove, Button::ToggleVisibility)
        } else {
            (
                Button::RemovePaint(index),
                Button::TogglePaintVisibility(index),
            )
        }
    }

    fn has_plus(self, bound: bool) -> bool {
        self.visible.style.is_none() || self.visible.add_paint && !bound
    }

    fn show_variable(self, available: bool) -> bool {
        available && self.visible.stacked_paints == 0
    }

    fn paint_y(self, index: usize) -> f32 {
        self.top + index as f32 * PAINT_PITCH
    }

    fn column(self, row: f32, column: usize) -> Rect {
        let full = (self.panel.size.x - 2.0 * PAD_X - TRAILING_RAIL).max(0.0);
        let width = ((full - COLUMN_GAP) / 2.0).max(0.0);
        let x = self.panel.origin.x + PAD_X;
        let y = self.top + Self::paint_delta(self.visible) + row * PITCH;
        match column {
            0 => Rect::xywh(x, y, width, HEIGHT),
            1 => Rect::xywh(x + width + COLUMN_GAP, y, width, HEIGHT),
            _ => Rect::xywh(x, y, full, HEIGHT),
        }
    }

    fn right(self) -> f32 {
        self.panel.origin.x + self.panel.size.x - PAD_X
    }

    pub(super) fn button(self, button: Button) -> Rect {
        let (offset, y) = match button {
            Button::ToggleVisibility => (2.0 * HEIGHT, self.top),
            Button::Remove => (HEIGHT, self.top),
            Button::Add => (HEIGHT, self.top - SECTION_HEADER_HEIGHT),
            Button::RemovePaint(index) => (HEIGHT, self.paint_y(index)),
            Button::TogglePaintVisibility(index) => (2.0 * HEIGHT, self.paint_y(index)),
        };
        Rect::xywh(self.right() - offset, y, HEIGHT, HEIGHT)
    }

    fn opacity(self, index: usize) -> Rect {
        Rect::xywh(
            self.right() - 2.0 * HEIGHT - 3.0 - OPACITY_WIDTH,
            self.paint_y(index),
            OPACITY_WIDTH,
            HEIGHT,
        )
    }

    fn paint_hex(self, index: usize, show_variable: bool) -> Rect {
        let left = self.panel.origin.x + PAD_X;
        let variable = if show_variable {
            COLOR_VARIABLE_BUTTON_W + COLOR_VARIABLE_GAP
        } else {
            0.0
        };
        Rect::xywh(
            left,
            self.paint_y(index),
            (self.opacity(index).origin.x - left - variable).max(0.0),
            HEIGHT,
        )
    }

    fn variable(self) -> Rect {
        let hex = self.paint_hex(0, true);
        Rect::xywh(
            hex.origin.x + hex.size.x + COLOR_VARIABLE_GAP,
            self.top,
            COLOR_VARIABLE_BUTTON_W,
            HEIGHT,
        )
    }

    fn swatch(self, index: usize, show_variable: bool, touch: bool) -> Rect {
        let hex = self.paint_hex(index, show_variable);
        Rect {
            size: Point2D::new(color_swatch_action_width(touch).min(hex.size.x), HEIGHT),
            ..hex
        }
    }

    pub(super) fn triggers(self) -> [(Edge, Rect); 4] {
        [
            (Edge::Position, self.column(1.0, 0)),
            (Edge::Join, self.column(2.0, 0)),
            (Edge::Cap, self.column(2.0, 1)),
            (Edge::Style, self.column(3.0, 2)),
        ]
    }

    pub(crate) fn inputs(
        self,
        show_variable: bool,
        bound: bool,
    ) -> impl Iterator<Item = (F, Rect)> {
        let active = self.visible.style.is_some();
        let dashed = self.visible.style == Some(Style::Dashed);
        let custom = self.visible.style == Some(Style::Custom);
        let show_variable = self.show_variable(show_variable);
        (0..self.visible.stacked_paints.max(1))
            .filter(move |_| active && !bound)
            .flat_map(move |index| {
                let (hex, opacity) = self.paint_fields(index);
                [
                    (hex, self.paint_hex(index, show_variable)),
                    (opacity, self.opacity(index)),
                ]
                .into_iter()
                .filter(move |(field, _)| *field == hex || self.visible.opacity)
            })
            .chain(
                [
                    (active, F::StrokeWidth, self.column(1.0, 1)),
                    (dashed, F::StrokeDash, self.column(4.0, 0)),
                    (dashed, F::StrokeGap, self.column(4.0, 1)),
                    (custom, F::StrokePattern, self.column(4.0, 2)),
                ]
                .into_iter()
                .filter_map(|(visible, field, rect)| visible.then_some((field, rect))),
            )
    }

    pub(crate) fn actions(self, show_variable: bool, bound: bool, touch: bool) -> Vec<(A, Rect)> {
        if !self.visible.editable {
            return Vec::new();
        }
        let mut actions = Vec::new();
        if self.has_plus(bound) {
            actions.push((A::PathStroke(Button::Add), self.button(Button::Add)));
        }
        if self.visible.style.is_none() {
            return actions;
        }
        let show_variable = self.show_variable(show_variable);
        for index in 0..self.visible.stacked_paints.max(1) {
            let (remove, eye) = self.paint_buttons(index);
            actions.push((A::PathStroke(remove), self.button(remove)));
            if self.visible.eye && !bound {
                actions.push((A::PathStroke(eye), self.button(eye)));
            }
            if !bound {
                let target = if self.visible.stacked_paints == 0 {
                    ColorTarget::Stroke
                } else {
                    ColorTarget::StrokePaint(index)
                };
                actions.push((
                    A::OpenColorPicker(target),
                    self.swatch(index, show_variable, touch),
                ));
            }
        }
        if show_variable {
            actions.push((
                A::ToggleColorVariablePicker(ColorTarget::Stroke),
                self.variable(),
            ));
        }
        actions
    }

    pub(crate) fn bottom(self) -> f32 {
        match self.visible.style {
            None => self.top + SECTION_GAP,
            Some(style) => {
                self.top
                    + Self::paint_delta(self.visible)
                    + if style == Style::Solid { 3.0 } else { 4.0 } * PITCH
                    + HEIGHT
                    + 12.0
                    + SECTION_GAP
            }
        }
    }
}

pub(super) fn field_label(panel: &PropertyPanel, field: F) -> &'static str {
    let (en, zh) = match field {
        F::StrokeHex | F::StrokePaintHex(_) => ("Stroke color", "描边颜色"),
        F::StrokeOpacity | F::StrokePaintOpacity(_) => ("Stroke opacity", "描边不透明度"),
        F::StrokeWidth => ("Weight", "粗细"),
        F::StrokeDash => ("Dash", "虚线"),
        F::StrokeGap => ("Gap", "间距"),
        F::StrokePattern => ("Dashes and gaps", "虚线和间距"),
        _ => return "",
    };
    shape_style::control_text(panel.locale, en, zh)
}

fn label(cx: &mut PaintCx<'_>, panel: &PropertyPanel, rect: Rect, text: &str) {
    let rect = Rect::xywh(rect.origin.x, rect.origin.y - 16.0, rect.size.x, 12.0);
    paint::text(cx, rect, text, 0.0, 10.0, panel.theme.muted_foreground);
}

fn input(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    edit: &EditContext<'_>,
    rect: Rect,
    field: F,
    value: &str,
    paint_surface: bool,
) {
    let theme = &panel.theme;
    let prefix = match field {
        F::StrokeWidth => "W",
        F::StrokeDash => "D",
        F::StrokeGap => "G",
        _ => "",
    };
    let suffix = matches!(field, F::StrokeOpacity | F::StrokePaintOpacity(_));
    if paint_surface {
        cx.backend.fill_round_rect(rect, INPUT_RADIUS, theme.input);
    }
    if edit.focus == Some(field) {
        cx.backend
            .stroke_round_rect(rect, INPUT_RADIUS, theme.ring, 1.0);
    }
    paint::text(cx, rect, prefix, 8.0, 11.0, theme.muted_foreground);
    if suffix {
        paint::text(
            cx,
            rect,
            "%",
            rect.size.x - 15.0,
            10.0,
            theme.muted_foreground,
        );
    }
    let left = if prefix.is_empty() { 7.0 } else { 24.0 };
    let right = if suffix { 16.0 } else { 5.0 };
    let contents = Rect::xywh(
        rect.origin.x + left,
        rect.origin.y,
        (rect.size.x - left - right).max(0.0),
        rect.size.y,
    );
    let baseline = rect.origin.y + rect.size.y / 2.0 + 4.0;
    if !edit.paint_input_view_at(cx, theme, field, contents, 12.0, 0.0, baseline) {
        cx.backend.save();
        cx.backend.clip_rect(contents);
        paint::text(cx, contents, value, 0.0, 12.0, theme.foreground);
        cx.backend.restore();
    }
}

pub(super) fn paint_section(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    profile: &Profile,
    rect: Rect,
    y: f32,
    edit: &EditContext<'_>,
) -> f32 {
    let layout = Layout::new(rect, y, profile.layout);
    let theme = &panel.theme;
    paint_section_label(
        cx,
        theme,
        panel.labels.stroke,
        rect.origin.x,
        y,
        rect.size.x,
    );
    let bound = panel.stroke_variable_ref.as_deref();
    if layout.has_plus(bound.is_some()) {
        paint::button_icon(
            cx,
            theme,
            layout.button(Button::Add),
            Icon::Plus,
            profile.layout.editable,
        );
    }
    if profile.layout.style.is_some() {
        let variable_available = bound.is_some() || panel.color_variable_count > 0;
        let show_variable = layout.show_variable(variable_available);
        for index in 0..profile.layout.stacked_paints.max(1) {
            paint_row(cx, panel, profile, layout, edit, index, show_variable);
        }
        if show_variable {
            super::super::property_panel_color_variables::paint_color_variable_button(
                cx,
                theme,
                layout.variable(),
                bound.is_some(),
            );
        }
        for (key, rect) in layout.inputs(variable_available, bound.is_some()) {
            if !key.is_hex() && !matches!(key, F::StrokeOpacity | F::StrokePaintOpacity(_)) {
                label(cx, panel, rect, field_label(panel, key));
                input(
                    cx,
                    panel,
                    edit,
                    rect,
                    key,
                    &profile.initial(key).unwrap_or_default(),
                    true,
                );
            }
        }
        for (edge, rect) in layout.triggers() {
            label(cx, panel, rect, edges::label(panel, edge));
            edges::paint_trigger(cx, panel, edge, rect);
        }
    }
    let bottom = layout.bottom();
    paint_section_divider(cx, theme, rect.origin.x, bottom - SECTION_GAP, rect.size.x);
    bottom
}

fn paint_row(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    profile: &Profile,
    layout: Layout,
    edit: &EditContext<'_>,
    index: usize,
    show_variable: bool,
) {
    let theme = &panel.theme;
    let bound = panel.stroke_variable_ref.as_deref();
    let (hex_key, opacity_key) = layout.paint_fields(index);
    let hex = layout.paint_hex(index, show_variable);
    let opacity = layout.opacity(index);
    let has_opacity = profile.layout.opacity && bound.is_none();
    let shared = has_opacity && !show_variable;
    let surface = if shared {
        Rect::xywh(
            hex.origin.x,
            hex.origin.y,
            hex.size.x + opacity.size.x,
            HEIGHT,
        )
    } else {
        hex
    };
    cx.backend
        .fill_round_rect(surface, INPUT_RADIUS, theme.input);
    if shared {
        cx.backend.fill_rect(
            Rect::xywh(opacity.origin.x, opacity.origin.y, 1.0, HEIGHT),
            theme.border,
        );
    }
    let color = profile
        .paints
        .get(index)
        .map_or_else(|| panel.snapshot.stroke_swatch_color(), |row| row.color)
        .with_alpha(1.0);
    cx.backend.fill_round_rect(
        Rect::xywh(hex.origin.x + 4.0, hex.origin.y + 4.0, 16.0, 16.0),
        4.0,
        color,
    );
    if edit.focus == Some(hex_key) {
        cx.backend
            .stroke_round_rect(hex, INPUT_RADIUS, theme.ring, 1.0);
    }
    super::super::property_panel_stroke::paint_stroke_hex_text(
        cx,
        theme,
        edit,
        bound,
        color,
        hex,
        Some(hex_key),
    );
    if has_opacity {
        input(
            cx,
            panel,
            edit,
            opacity,
            opacity_key,
            &profile.initial(opacity_key).unwrap_or_default(),
            !shared,
        );
    }
    let (remove, eye) = layout.paint_buttons(index);
    paint::button_icon(
        cx,
        theme,
        layout.button(remove),
        Icon::Minus,
        profile.layout.editable,
    );
    paint::button_icon(
        cx,
        theme,
        layout.button(eye),
        if profile.paint_hidden(index) {
            Icon::EyeOff
        } else {
            Icon::Eye
        },
        profile.layout.editable && profile.layout.eye && bound.is_none(),
    );
}

pub(super) fn paint_effect_focus(cx: &mut PaintCx<'_>, panel: &PropertyPanel, rail: Rect, y: f32) {
    if panel.stroke_edge_focus == Some((Edge::EffectsAdd, None)) {
        let rect = crate::widgets::property_panel_inputs::section_add_target(
            rail.origin.x,
            y,
            rail.size.x,
            panel.density_scale > 1.0,
        );
        cx.backend
            .stroke_round_rect(rect, 5.0, panel.theme.ring, 1.0);
    }
}
