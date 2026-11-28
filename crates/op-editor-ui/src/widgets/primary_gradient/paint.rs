use super::geometry::Layout;
use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::{PaintCx, PropertyPanel};
use crate::{Color, Point2D, Rect, TextLayout};
use op_editor_core::primary_gradient::{
    self as model, GradientField, GradientInspector, StopColorFormat,
};
use op_editor_core::{EditorState, PropertyFocus};

fn text(cx: &mut PaintCx<'_>, value: &str, at: Point2D, color: Color) {
    let layout = TextLayout::single_run(
        value,
        "system-ui",
        12.0,
        color.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(&layout, at);
}

fn label(cx: &mut PaintCx<'_>, rect: Rect, value: &str, pad: f32, color: Color) {
    text(
        cx,
        value,
        Point2D::new(rect.origin.x + pad, rect.origin.y + rect.size.y / 2.0 + 4.0),
        color,
    );
}

fn icon(cx: &mut PaintCx<'_>, at: Rect, icon: Icon, color: Color) {
    draw_icon(
        cx.backend,
        icon,
        Point2D::new(
            at.origin.x + (at.size.x - 14.0) / 2.0,
            at.origin.y + (at.size.y - 14.0) / 2.0,
        ),
        14.0,
        color,
        1.4,
    );
}

fn checker(cx: &mut PaintCx<'_>, rect: Rect, size: f32, radius: f32) {
    cx.backend.save();
    cx.backend.clip_round_rect(rect, radius);
    cx.backend.fill_rect(rect, Color::WHITE.with_alpha(0.58));
    for row in 0..(rect.size.y / size).ceil() as usize {
        for col in (row % 2..(rect.size.x / size).ceil() as usize).step_by(2) {
            cx.backend.fill_rect(
                Rect::xywh(
                    rect.origin.x + col as f32 * size,
                    rect.origin.y + row as f32 * size,
                    size,
                    size,
                ),
                Color::BLACK.with_alpha(0.36),
            );
        }
    }
    cx.backend.restore();
}

fn gradient(cx: &mut PaintCx<'_>, rect: Rect, radius: f32, stops: &[(f32, Color)], opacity: f32) {
    if opacity < 1.0 || stops.iter().any(|(_, color)| color.a < 1.0) {
        checker(cx, rect, 4.0, radius);
    }
    match stops {
        [] => {}
        [(_, color)] => {
            cx.backend
                .fill_round_rect(rect, radius, color.with_alpha(color.a * opacity))
        }
        _ => cx
            .backend
            .fill_round_rect_linear_gradient(rect, radius, stops, 90.0, opacity),
    }
}

fn stops(summary: &[super::super::property_panel::GradientStopSummary]) -> Vec<(f32, Color)> {
    let mut stops: Vec<_> = summary
        .iter()
        .map(|stop| (stop.offset, stop.color))
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops
}

pub(crate) fn paint_entry(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    summary: &[super::super::property_panel::GradientStopSummary],
    value: &str,
    opacity: f32,
) {
    cx.backend.fill_round_rect(rect, 4.0, theme.muted);
    if rect.size.x >= 22.0 {
        gradient(
            cx,
            Rect::xywh(rect.origin.x + 4.0, rect.origin.y + 4.0, 16.0, 16.0),
            4.0,
            &stops(summary),
            opacity,
        );
    }
    if rect.size.x >= 62.0 {
        label(cx, rect, value, 24.0, theme.foreground);
    }
}

fn frame(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect) {
    cx.backend
        .fill_round_rect(rect, 8.0, theme.editor_panel_colors().0);
    cx.backend.stroke_round_rect(rect, 8.0, theme.border, 1.0);
}

pub(crate) fn field(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    focus: PropertyFocus,
    rect: Rect,
    initial: &str,
    pad: f32,
    unit: &str,
) {
    cx.backend.fill_round_rect(rect, 4.0, theme.muted);
    let suffix = if unit.is_empty() { 0.0 } else { 15.0 };
    let text_rect = Rect::xywh(
        rect.origin.x + pad,
        rect.origin.y,
        (rect.size.x - pad - suffix - 4.0).max(0.0),
        rect.size.y,
    );
    if edit.focus == Some(focus) {
        cx.backend.stroke_round_rect(rect, 4.0, theme.primary, 1.0);
    }
    if !edit.paint_input_view_at(
        cx,
        theme,
        focus,
        text_rect,
        12.0,
        0.0,
        rect.origin.y + rect.size.y / 2.0 + 4.0,
    ) {
        label(
            cx,
            rect,
            edit.value_for(focus, initial),
            pad,
            theme.foreground,
        );
    }
    if !unit.is_empty() {
        label(cx, rect, unit, rect.size.x - 13.0, theme.muted_foreground);
    }
}

pub fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    panel: &PropertyPanel,
    inspector: Rect,
    w: f32,
    h: f32,
) {
    let Some(layout) = Layout::from_editor(state, panel, inspector, w, h) else {
        return;
    };
    let ui = model::session(state).unwrap();
    let raw = model::stops(state).unwrap();
    let theme = &panel.theme;
    let edit = EditContext {
        focus: panel.focus,
        draft: &panel.draft,
        input: &panel.input,
        caret: panel.caret_pos,
        select_all: panel.select_all,
        now_ms: panel.now_ms,
    };
    let t = |key| op_i18n::translate(panel.locale, key);
    frame(cx, theme, layout.frame);
    cx.backend
        .fill_round_rect(layout.tabs_bg(), 5.0, theme.muted);
    cx.backend.fill_round_rect(layout.tab(1), 4.0, theme.accent);
    for (i, glyph) in [Icon::Square, Icon::Layers, Icon::Image, Icon::Sparkles]
        .into_iter()
        .enumerate()
    {
        icon(
            cx,
            layout.tab(i),
            glyph,
            if i == 1 {
                theme.foreground
            } else {
                theme.muted_foreground
            },
        );
    }
    icon(cx, layout.blend(), Icon::Palette, theme.muted_foreground);
    cx.backend
        .fill_round_rect(layout.selector(), 4.0, theme.muted);
    label(
        cx,
        layout.selector(),
        t("fill.linear"),
        8.0,
        theme.foreground,
    );
    let select = layout.selector();
    icon(
        cx,
        Rect::xywh(
            select.origin.x + select.size.x - 26.0,
            select.origin.y,
            24.0,
            select.size.y,
        ),
        Icon::ChevronDown,
        theme.muted_foreground,
    );
    gradient(
        cx,
        layout.rail(),
        5.0,
        &stops(&panel.snapshot.gradient_stops),
        1.0,
    );
    for (i, stop) in panel.snapshot.gradient_stops.iter().enumerate() {
        let handle = layout.handle(stop.offset);
        let square = Rect::xywh(handle.origin.x, handle.origin.y, 20.0, 20.0);
        gradient(cx, square, 4.0, &[(0.0, stop.color)], 1.0);
        let stroke = if ui.active_stop == Some(i) {
            theme.primary
        } else {
            theme.border
        };
        cx.backend.stroke_round_rect(square, 4.0, stroke, 2.0);
        icon(
            cx,
            Rect::xywh(handle.origin.x + 3.0, handle.origin.y + 15.0, 14.0, 10.0),
            Icon::ChevronDown,
            stroke,
        );
    }
    label(
        cx,
        layout.stops_label(),
        t("fill.stops"),
        0.0,
        theme.foreground,
    );
    icon(cx, layout.add(), Icon::Plus, theme.muted_foreground);
    cx.backend.save();
    cx.backend.clip_rect(layout.row_list());
    for i in layout.rows() {
        let row = layout.row(i);
        let stop = &raw[i];
        if ui.active_stop == Some(i) {
            cx.backend
                .fill_rect(row.wash, theme.primary.with_alpha(0.16));
        }
        for (focus, rect, pad, unit) in [
            (GradientField::Position(i), row.position, 8.0, "%"),
            (GradientField::Hex(i), row.hex, 24.0, ""),
            (GradientField::Opacity(i), row.opacity, 8.0, "%"),
        ] {
            field(
                cx,
                theme,
                &edit,
                PropertyFocus::LinearGradient(focus),
                rect,
                &model::field_value(focus, stop),
                pad,
                unit,
            );
        }
        gradient(
            cx,
            row.swatch,
            4.0,
            &[(0.0, panel.snapshot.gradient_stops[i].color)],
            1.0,
        );
        if ui.swatch_focus == Some(i) {
            cx.backend
                .stroke_round_rect(row.swatch, 4.0, theme.primary, 1.5);
        }
        icon(
            cx,
            row.remove,
            Icon::Minus,
            theme
                .muted_foreground
                .with_alpha(if raw.len() > 2 { 1.0 } else { 0.48 }),
        );
    }
    cx.backend.restore();
    if ui.type_menu_open {
        let row = layout.menu_row(0);
        frame(
            cx,
            theme,
            Rect::xywh(row.origin.x, row.origin.y, row.size.x, 120.0),
        );
        for (i, value) in [t("fill.linear"), t("fill.radial"), "Angular", "Mesh"]
            .into_iter()
            .enumerate()
        {
            let row = layout.menu_row(i);
            if i == 0 {
                cx.backend.fill_round_rect(row, 4.0, theme.accent);
            }
            label(
                cx,
                row,
                value,
                10.0,
                if i < 2 {
                    theme.foreground
                } else {
                    theme.muted_foreground.with_alpha(0.52)
                },
            );
        }
    }
    if let Some(i) = ui.nested_stop.filter(|&i| i < raw.len()) {
        paint_nested(cx, theme, &edit, layout, i, &raw[i], ui);
    }
}

fn paint_nested(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    layout: Layout,
    i: usize,
    stop: &jian_ops_schema::style::GradientStop,
    ui: &GradientInspector,
) {
    let g = layout.nested(i);
    let [r, gc, b, a] = model::rgba(&stop.color).map(|v| f32::from(v) / 255.0);
    let (h, s, v) = op_editor_core::rgb_to_hsv((r, gc, b));
    let (hr, hg, hb) = op_editor_core::hsv_to_rgb(h, 1.0, 1.0);
    let hue_color = Color {
        r: hr,
        g: hg,
        b: hb,
        a: 1.0,
    };
    let solid = Color {
        r,
        g: gc,
        b,
        a: 1.0,
    };
    frame(cx, theme, g.frame);
    cx.backend.fill_round_rect_linear_gradient(
        g.sv,
        6.0,
        &[(0.0, Color::WHITE), (1.0, hue_color)],
        90.0,
        1.0,
    );
    cx.backend.fill_round_rect_linear_gradient(
        g.sv,
        6.0,
        &[(0.0, Color::BLACK), (1.0, Color::BLACK.with_alpha(0.0))],
        0.0,
        1.0,
    );
    let spectrum: Vec<_> = (0..=6)
        .map(|i| {
            let (r, g, b) = op_editor_core::hsv_to_rgb(i as f32 * 60.0, 1.0, 1.0);
            (i as f32 / 6.0, Color { r, g, b, a: 1.0 })
        })
        .collect();
    gradient(cx, g.hue, 7.0, &spectrum, 1.0);
    gradient(
        cx,
        g.alpha,
        7.0,
        &[(0.0, solid.with_alpha(0.0)), (1.0, solid)],
        1.0,
    );
    for (rect, tx, ty, color) in [
        (g.sv, s, 1.0 - v, solid),
        (g.hue, (h / 360.0).rem_euclid(1.0), 0.5, hue_color),
        (g.alpha, a, 0.5, solid),
    ] {
        let x = rect.origin.x + rect.size.x * tx;
        let y = rect.origin.y + rect.size.y * ty;
        let dot = Rect::xywh(x - 5.0, y - 5.0, 10.0, 10.0);
        cx.backend.fill_round_rect(dot, 5.0, color);
        cx.backend.stroke_round_rect(dot, 5.0, Color::WHITE, 2.0);
    }
    cx.backend.fill_round_rect(g.format, 6.0, theme.muted);
    if ui.format_focus && ui.format_menu.is_none() {
        cx.backend
            .stroke_round_rect(g.format, 6.0, theme.primary, 1.0);
    }
    label(cx, g.format, ui.color_format.name(), 8.0, theme.foreground);
    icon(
        cx,
        Rect::xywh(g.format.origin.x + 38.0, g.format.origin.y, 20.0, 24.0),
        Icon::ChevronDown,
        theme.muted_foreground,
    );
    for (column, which) in ui.color_format.fields(i).enumerate() {
        let rect = g.input(ui.color_format, column);
        // CSS can have a long alpha value. Keep inactive and edited text
        // inside the same field rather than painting across sibling chrome.
        cx.backend.save();
        cx.backend.clip_rect(rect);
        field(
            cx,
            theme,
            edit,
            PropertyFocus::LinearGradient(which),
            rect,
            &model::field_value(which, stop),
            8.0,
            "",
        );
        cx.backend.restore();
    }
    if let Some(highlight) = ui.format_menu {
        frame(cx, theme, g.format_menu);
        for (index, format) in StopColorFormat::ALL.into_iter().enumerate() {
            let r = g.format_option(index);
            if format == highlight {
                cx.backend.fill_round_rect(r, 4.0, theme.accent);
            }
            label(cx, r, format.name(), 8.0, theme.foreground);
            if format == ui.color_format {
                icon(
                    cx,
                    Rect::xywh(r.origin.x + 90.0, r.origin.y, 24.0, r.size.y),
                    Icon::Check,
                    theme.muted_foreground,
                );
            }
        }
    }
}
