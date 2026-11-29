//! Paint the same color geometry used for pointer and semantic bounds.

use super::{field_focused, for_card, Focus, Format};
use crate::widgets::property_panel_inner_shadow::{model, shader_loaded, EditorState, Layout};
use crate::widgets::{
    color_picker, draw_icon, property_panel_text_input, text_metrics, Icon, PaintCx,
};
use crate::{Color, Point2D, Rect, TextLayout, Theme};

pub(in crate::widgets::property_panel_inner_shadow) fn draw(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    layout: Layout,
    view: &shader_loaded::View,
    now: u64,
) {
    let Some((picker, popup)) = model::shader_color(state).zip(for_card(state, layout, view))
    else {
        return;
    };
    let k = popup.scale;
    let format = picker.format;
    cx.backend
        .fill_round_rect(popup.frame, 8.0 * k, theme.popover);
    cx.backend
        .stroke_round_rect(popup.frame, 8.0 * k, theme.border, 1.0);
    let plane = popup.control(Focus::Plane, format);
    let hue = popup.control(Focus::Hue, format);
    color_picker::paint_hsv(cx, plane, hue, picker.hsv, 8.0 * k, 7.0 * k);
    for control in [Focus::Plane, Focus::Hue] {
        if picker.focus == control {
            crate::workspace_accessibility::paint_focus(
                cx.backend,
                popup.control(control, format),
                7.0 * k,
                theme,
            );
        }
    }
    let eye = popup.control(Focus::Pipette, format);
    cx.backend.fill_round_rect(eye, 6.0 * k, theme.muted);
    // Pipette glyph at the same 24px control as the reference. Pixel
    // sampling is not available through both hosts' existing color picker.
    let icon = eye.origin + Point2D::splat(5.0 * k);
    for path in [
        "m12 8 4 4",
        "m9 11 4 4",
        "M11 13 4.5 19.5a2.1 2.1 0 0 1-2.9 0 2.1 2.1 0 0 1 0-2.9L8 10",
        "m13 9 5.6-5.6a2.1 2.1 0 0 1 3 3L16 12",
    ] {
        cx.backend
            .stroke_svg_path(path, icon, 14.0 * k, theme.foreground, 1.5);
    }
    let trigger = popup.control(Focus::Format, format);
    button(cx, theme, trigger, format.name(), k);
    if picker.focus == Focus::Format && picker.menu.is_none() {
        crate::workspace_accessibility::paint_focus(cx.backend, trigger, 6.0 * k, theme);
    }
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        trigger.origin + Point2D::new(42.0, 5.0) * k,
        14.0 * k,
        theme.muted_foreground,
        1.4,
    );
    for (i, field) in picker.fields().enumerate() {
        let r = popup.control(Focus::Input(i), format);
        let font = 11.0 * k;
        let baseline = jian_widgets::centered_text_baseline_y(r, font);
        cx.backend.fill_round_rect(r, 6.0 * k, theme.muted);
        cx.backend.save();
        cx.backend.clip_rect(r);
        if field_focused(state, field) {
            property_panel_text_input::paint_text_input_view(
                cx,
                theme,
                &state.ui.property_input,
                r,
                font,
                8.0 * k,
                baseline,
                now,
                "",
                true,
            );
        } else if let Some(value) = model::shader_color_field_value(state, field) {
            let fitted = text_metrics::fit_chrome(cx.backend, &value, r.size.x - 16.0 * k, font);
            line(
                cx,
                &fitted,
                Point2D::new(r.origin.x + 8.0 * k, baseline),
                font,
                theme.foreground,
            );
        }
        cx.backend.restore();
        if picker.focus == Focus::Input(i) {
            crate::workspace_accessibility::paint_focus(cx.backend, r, 6.0 * k, theme);
        }
    }
    if let Some(highlight) = picker.menu {
        cx.backend
            .fill_round_rect(popup.menu(), 8.0 * k, theme.popover);
        cx.backend
            .stroke_round_rect(popup.menu(), 8.0 * k, theme.border, 1.0);
        for (i, option) in Format::ALL.into_iter().enumerate() {
            let r = popup.option(i);
            if option == highlight {
                cx.backend.fill_round_rect(r, 4.0 * k, theme.accent);
            }
            title(cx, theme, r, option.name(), k);
            if option == format {
                draw_icon(
                    cx.backend,
                    Icon::Check,
                    r.origin + Point2D::new(91.0, 7.0) * k,
                    14.0 * k,
                    theme.muted_foreground,
                    1.4,
                );
            }
        }
    }
}

fn button(cx: &mut PaintCx<'_>, theme: &Theme, r: Rect, text: &str, scale: f32) {
    cx.backend.fill_round_rect(r, 6.0 * scale, theme.muted);
    title(cx, theme, r, text, scale);
}

fn title(cx: &mut PaintCx<'_>, theme: &Theme, r: Rect, text: &str, scale: f32) {
    let font = 11.0 * scale;
    line(
        cx,
        text,
        Point2D::new(
            r.origin.x + 8.0 * scale,
            jian_widgets::centered_text_baseline_y(r, font),
        ),
        font,
        theme.foreground,
    );
}

fn line(cx: &mut PaintCx<'_>, text: &str, at: Point2D, font: f32, color: Color) {
    let layout = TextLayout::single_run(
        text,
        text_metrics::CHROME_FONT_FAMILY,
        font,
        color.to_jian(),
        Point2D::ZERO,
    );
    cx.backend.draw_text(&layout, at);
}
