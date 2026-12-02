//! Stroke-section paint and geometry helpers for the property panel.

use crate::theme::Theme;
use crate::util::format_panel_number;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel::{open_stroke_cap::OpenCapRow, NodeSnapshot};
use crate::widgets::property_panel_action::PropertyPanelAction;
use crate::widgets::property_panel_color_variables::paint_color_variable_button;
use crate::widgets::property_panel_inputs::{
    format_color_hex, paint_input_with_prefix_focused_state, paint_section_divider,
    paint_section_label, COLOR_VARIABLE_BUTTON_W, COLOR_VARIABLE_GAP, INPUT_HEIGHT, INPUT_RADIUS,
    PAD_X, SECTION_GAP,
};
use crate::widgets::property_panel_mode_popover as mode_popover;
use crate::widgets::property_panel_sections::{EditContext, PropertyLabels};
use crate::widgets::text_metrics;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, TextLayout};
use op_editor_core::{PaddingEditMode, PropertyFocus};

const SIDE_GRID_TOP_GAP: f32 = 8.0;
const SIDE_GRID_GAP: f32 = 6.0;
const SECTION_TRAILING_GAP: f32 = 12.0;
const RADIO_SIZE: f32 = 14.0;
const RADIO_GUTTER: f32 = 26.0;

struct StrokeSideGridRefs<'a, 'b> {
    theme: &'a Theme,
    snapshot: &'a NodeSnapshot,
    edit: &'a EditContext<'b>,
}

pub(crate) fn stroke_section_body_height(mode: PaddingEditMode, open_cap: bool) -> f32 {
    // Single mode has no per-side grid. Only confirmed open segments add Cap.
    if mode == PaddingEditMode::Single {
        let rows = if open_cap {
            OpenCapRow::BODY_HEIGHT
        } else {
            INPUT_HEIGHT
        };
        return rows + SECTION_TRAILING_GAP;
    }
    let rows = if mode == PaddingEditMode::Individual {
        2.0
    } else {
        1.0
    };
    INPUT_HEIGHT
        + SIDE_GRID_TOP_GAP
        + INPUT_HEIGHT * rows
        + SIDE_GRID_GAP * (rows - 1.0)
        + SECTION_TRAILING_GAP
}

/// Shared anchors for paint, pointer hit and keyboard travel.
/// Ordinary strokes keep their inline width or per-side grid.
pub(crate) struct StrokeFieldsLayout {
    pub paint: Rect,
    pub width: Option<Rect>,
    pub variable: Option<Rect>,
    cap: Option<OpenCapRow>,
}

impl StrokeFieldsLayout {
    pub(crate) fn new(
        x: f32,
        y: f32,
        width: f32,
        mode: PaddingEditMode,
        show_variable: bool,
        open_cap: bool,
    ) -> Self {
        let panel = Rect::xywh(x, y, width, 0.0);
        let grouped =
            (mode == PaddingEditMode::Single && open_cap).then(|| OpenCapRow::width_rect(panel, y));
        let inline = mode == PaddingEditMode::Single && grouped.is_none();
        let variable_space = if show_variable {
            COLOR_VARIABLE_BUTTON_W + COLOR_VARIABLE_GAP
        } else {
            0.0
        };
        let paint_right = grouped.map_or(x + width - PAD_X, |r| r.origin.x + r.size.x);
        let paint_left = x + PAD_X;
        let inline_space = if inline { 68.0 } else { 0.0 };
        let height = grouped.map_or(INPUT_HEIGHT, |r| r.size.y);
        let paint = Rect::xywh(
            paint_left,
            y,
            (paint_right - paint_left - inline_space - variable_space).max(0.0),
            height,
        );
        let width = grouped
            .or_else(|| inline.then(|| Rect::xywh(paint_right - 60.0, y, 60.0, INPUT_HEIGHT)));
        let variable = show_variable.then(|| {
            Rect::xywh(
                paint.origin.x + paint.size.x + COLOR_VARIABLE_GAP,
                y,
                COLOR_VARIABLE_BUTTON_W,
                height,
            )
        });
        let cap = grouped.map(|r| OpenCapRow::new(panel, r.origin.y));
        Self {
            paint,
            width,
            variable,
            cap,
        }
    }
}

fn side_grid_y(row_y: f32) -> f32 {
    row_y + INPUT_HEIGHT + SIDE_GRID_TOP_GAP
}

pub(crate) fn stroke_side_input_rects(
    x: f32,
    row_y: f32,
    width: f32,
    mode: PaddingEditMode,
) -> Vec<(PropertyFocus, Rect)> {
    let usable_w = width - PAD_X * 2.0;
    let half_w = (usable_w - 8.0) / 2.0;
    let grid_y = side_grid_y(row_y);
    let cell = |col: f32, row: f32| Rect {
        origin: Point2D::new(
            x + PAD_X + col * (half_w + 8.0),
            grid_y + row * (INPUT_HEIGHT + SIDE_GRID_GAP),
        ),
        size: Point2D::new(half_w, INPUT_HEIGHT),
    };
    match mode {
        // Single mode keeps the width inline on the main row — no grid input.
        PaddingEditMode::Single => vec![],
        PaddingEditMode::Axis => vec![
            (PropertyFocus::StrokeRightWidth, cell(0.0, 0.0)),
            (PropertyFocus::StrokeTopWidth, cell(1.0, 0.0)),
        ],
        PaddingEditMode::Individual => vec![
            (PropertyFocus::StrokeTopWidth, cell(0.0, 0.0)),
            (PropertyFocus::StrokeRightWidth, cell(1.0, 0.0)),
            (PropertyFocus::StrokeBottomWidth, cell(0.0, 1.0)),
            (PropertyFocus::StrokeLeftWidth, cell(1.0, 1.0)),
        ],
    }
}

fn stroke_mode_gear_rect(x0: f32, y: f32, width: f32, touch_controls: bool) -> Rect {
    let gear_size = if touch_controls { 30.0 } else { 18.0 };
    Rect {
        origin: Point2D::new(x0 + width - PAD_X - gear_size, y + 11.0 - gear_size / 2.0),
        size: Point2D::new(gear_size, gear_size),
    }
}

fn stroke_mode_popover_layout(
    x0: f32,
    y: f32,
    width: f32,
    touch_controls: bool,
) -> (Rect, Rect, [Rect; 3]) {
    let gear = stroke_mode_gear_rect(x0, y, width, touch_controls);
    let pop_box = mode_popover::mode_popover_rect_from_gear(gear, width, touch_controls);
    (
        gear,
        pop_box,
        mode_popover::mode_popover_rows(pop_box, touch_controls),
    )
}

pub(crate) fn push_stroke_action_rects(
    out: &mut Vec<(PropertyPanelAction, Rect)>,
    x0: f32,
    y: f32,
    width: f32,
    popover_open: bool,
    touch_controls: bool,
) {
    let (gear, _box, rows) = stroke_mode_popover_layout(x0, y, width, touch_controls);
    out.push((PropertyPanelAction::ToggleStrokeModePopover, gear));
    if popover_open {
        for (i, rect) in rows.into_iter().enumerate() {
            out.push((
                PropertyPanelAction::SetStrokeMode(PaddingEditMode::ALL[i]),
                rect,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_stroke_mode_popover(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    locale: op_editor_core::Locale,
    active_mode: PaddingEditMode,
    hover: Option<usize>,
    x0: f32,
    y: f32,
    width: f32,
    touch_controls: bool,
) {
    let (_gear, pop_box, rows) = stroke_mode_popover_layout(x0, y, width, touch_controls);
    mode_popover::paint_mode_popover(
        cx,
        theme,
        locale,
        "stroke.title",
        active_mode,
        hover,
        pop_box,
        &rows,
        RADIO_SIZE,
        RADIO_GUTTER,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_stroke_section(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    snapshot: &NodeSnapshot,
    edit: &EditContext<'_>,
    labels: &PropertyLabels,
    stroke_variable_ref: Option<&str>,
    show_variable_button: bool,
    x: f32,
    y: f32,
    width: f32,
    mode: PaddingEditMode,
    open_cap: bool,
) -> (f32, Option<OpenCapRow>) {
    let section_y = y;
    let mut y = paint_section_label(cx, theme, labels.stroke, x, y, width);
    draw_icon(
        cx.backend,
        Icon::Settings,
        // Centre the 14px glyph in its 18×18 gear action rect
        // (x+width-PAD_X-18, section_y+2 — see stroke_mode_popover_layout).
        Point2D::new(x + width - PAD_X - 16.0, section_y + 4.0),
        14.0,
        theme.muted_foreground,
        1.5,
    );
    let fields = StrokeFieldsLayout::new(x, y, width, mode, show_variable_button, open_cap);
    paint_stroke_fields(cx, theme, snapshot, edit, stroke_variable_ref, &fields);
    // Per-side grid only in Axis / Individual mode.
    if mode != PaddingEditMode::Single {
        paint_stroke_side_grid(
            cx,
            StrokeSideGridRefs {
                theme,
                snapshot,
                edit,
            },
            x,
            y,
            width,
            mode,
        );
    }
    y += stroke_section_body_height(mode, open_cap);
    paint_section_divider(cx, theme, x, y, width);
    (y + SECTION_GAP, fields.cap)
}

fn paint_stroke_fields(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    snapshot: &NodeSnapshot,
    edit: &EditContext<'_>,
    stroke_variable_ref: Option<&str>,
    fields: &StrokeFieldsLayout,
) {
    let grouped_theme = fields.cap.is_some().then(|| Theme {
        muted: theme.input,
        ..*theme
    });
    let theme = grouped_theme.as_ref().unwrap_or(theme);
    let stroke_color = snapshot.stroke_swatch_color();
    let stroke_width = snapshot.stroke.map(|s| s.width).unwrap_or(0.0);
    let hex_rect = fields.paint;
    let hex_focused = edit.focus == Some(PropertyFocus::StrokeHex);
    cx.backend
        .fill_round_rect(hex_rect, INPUT_RADIUS, theme.muted);
    if hex_focused && stroke_variable_ref.is_none() {
        cx.backend
            .stroke_round_rect(hex_rect, INPUT_RADIUS, theme.primary, 1.5);
    }
    cx.backend.fill_round_rect(
        Rect {
            origin: Point2D::new(
                hex_rect.origin.x + 6.0,
                hex_rect.origin.y + (hex_rect.size.y - 16.0) * 0.5,
            ),
            size: Point2D::new(16.0, 16.0),
        },
        3.0,
        stroke_color,
    );
    paint_stroke_hex_text(
        cx,
        theme,
        edit,
        stroke_variable_ref,
        stroke_color,
        hex_rect,
        None,
    );
    if let Some(variable) = fields.variable {
        paint_color_variable_button(cx, theme, variable, stroke_variable_ref.is_some());
    }
    if let Some(width_rect) = fields.width {
        let wval = format_panel_number(stroke_width);
        paint_input_with_prefix_focused_state(
            cx,
            theme,
            width_rect,
            if fields.cap.is_some() { "W" } else { "" },
            edit.value_for(PropertyFocus::StrokeWidth, &wval),
            edit.focus == Some(PropertyFocus::StrokeWidth),
            edit.caret_at(PropertyFocus::StrokeWidth),
            edit.select_all_at(PropertyFocus::StrokeWidth),
            edit.input_at(PropertyFocus::StrokeWidth),
            edit.now_ms,
        );
    }
}

pub(super) const PATH_STROKE_HEX_INSET: f32 = 24.0;

pub(super) fn paint_stroke_hex_text(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    stroke_variable_ref: Option<&str>,
    stroke_color: crate::Color,
    hex_rect: Rect,
    path_focus: Option<PropertyFocus>,
) {
    let bare_hex = path_focus.is_some();
    let focus = path_focus.unwrap_or(PropertyFocus::StrokeHex);
    let hex_owned = format_color_hex(stroke_color);
    let variable_text = stroke_variable_ref.map(|name| format!("${name}"));
    let display = if bare_hex {
        hex_owned.trim_start_matches('#')
    } else {
        &hex_owned
    };
    let hex_text = variable_text
        .as_deref()
        .unwrap_or_else(|| edit.value_for(focus, display));
    let inset = if bare_hex {
        PATH_STROKE_HEX_INSET
    } else {
        30.0
    };
    let hex_x = hex_rect.origin.x + inset;
    let baseline = hex_rect.origin.y + 19.0 + (hex_rect.size.y - INPUT_HEIGHT) * 0.5;
    let painted_hex = stroke_variable_ref.is_none()
        && edit.paint_input_view_at(
            cx,
            theme,
            focus,
            Rect {
                origin: Point2D::new(hex_x, hex_rect.origin.y),
                size: Point2D::new(
                    (hex_rect.origin.x + hex_rect.size.x - 8.0 - hex_x).max(0.0),
                    hex_rect.size.y,
                ),
            },
            12.0,
            0.0,
            baseline,
        );
    if painted_hex {
        return;
    }
    let hex_layout = TextLayout::single_run(
        hex_text,
        "system-ui",
        12.0,
        (theme.foreground).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    if stroke_variable_ref.is_none() {
        edit.paint_selection_at(
            cx,
            theme,
            focus,
            hex_text,
            hex_x,
            baseline,
            12.0,
            hex_rect.origin.x + hex_rect.size.x - 8.0,
        );
    }
    cx.backend
        .draw_text(&hex_layout, Point2D::new(hex_x, baseline));
    if stroke_variable_ref.is_none() {
        if let Some(pos) = edit.caret_at(focus) {
            let w = text_metrics::measure_chrome(
                cx.backend,
                &hex_text[..pos.min(hex_text.len())],
                12.0,
            );
            cx.backend.fill_rect(
                Rect {
                    origin: Point2D::new(hex_x + w, hex_rect.origin.y + 6.0),
                    size: Point2D::new(1.5, hex_rect.size.y - 12.0),
                },
                theme.foreground,
            );
        }
    }
}

fn paint_stroke_side_grid(
    cx: &mut PaintCx<'_>,
    refs: StrokeSideGridRefs<'_, '_>,
    x: f32,
    row_y: f32,
    width: f32,
    mode: PaddingEditMode,
) {
    let widths = refs.snapshot.stroke_side_widths();
    for (focus, rect) in stroke_side_input_rects(x, row_y, width, mode) {
        let label = stroke_side_label(mode, focus);
        let value = match focus {
            PropertyFocus::StrokeTopWidth => widths[0],
            PropertyFocus::StrokeRightWidth => widths[1],
            PropertyFocus::StrokeBottomWidth => widths[2],
            PropertyFocus::StrokeLeftWidth => widths[3],
            _ => 0.0,
        };
        let value = format_panel_number(value);
        paint_input_with_prefix_focused_state(
            cx,
            refs.theme,
            rect,
            label,
            refs.edit.value_for(focus, &value),
            refs.edit.focus == Some(focus),
            refs.edit.caret_at(focus),
            refs.edit.select_all_at(focus),
            refs.edit.input_at(focus),
            refs.edit.now_ms,
        );
    }
}

fn stroke_side_label(mode: PaddingEditMode, focus: PropertyFocus) -> &'static str {
    match mode {
        PaddingEditMode::Single => "",
        PaddingEditMode::Axis => match focus {
            PropertyFocus::StrokeRightWidth | PropertyFocus::StrokeLeftWidth => "H",
            _ => "V",
        },
        PaddingEditMode::Individual => match focus {
            PropertyFocus::StrokeTopWidth => "T",
            PropertyFocus::StrokeRightWidth => "R",
            PropertyFocus::StrokeBottomWidth => "B",
            PropertyFocus::StrokeLeftWidth => "L",
            _ => "",
        },
    }
}
