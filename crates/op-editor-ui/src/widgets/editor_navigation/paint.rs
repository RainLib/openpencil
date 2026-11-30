use super::{
    layer_screen_rect,
    layout::{Motion, Surface, EDGE},
    rows::{t, Row},
    visual_view, Action, View,
};
use crate::{
    layout_scene::LayoutScene,
    widgets::{
        draw_icon, editor_state_ext::theme_for, host_canvas_geometry, layer_panel_paint,
        property_panel_text_input::paint_text_input_view, text_metrics, Icon, PaintCx,
    },
    Color, ImageBlendMode, Point2D, Rect, RenderBackend, TextLayout, Theme,
};
use op_editor_core::EditorState;

pub fn paint(
    backend: &mut dyn RenderBackend,
    state: &mut EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
    now: u64,
) {
    if super::search_available(state)
        && crate::widgets::browser_layer_ui::paint_prompt(backend, state, w, h, now)
    {
        return;
    }
    let ui = &mut state.editor_ui;
    ui.editor_navigation
        .begin_palette_frame(now, ui.reduced_motion);
    ui.editor_navigation
        .zoom_menu
        .begin_frame(now, ui.reduced_motion);
    let Some(view) = visual_view(state, now) else {
        return;
    };
    let Some(motion) = Motion::for_view(state, view, now) else {
        return;
    };
    if motion.opacity == 0.0 {
        return;
    }
    let Some(surface) = Surface::new(state, view, w, h) else {
        return;
    };
    let theme = theme_for(&state.editor_ui);
    let nav = &state.editor_ui.editor_navigation;
    let (mut fill, border) = theme.editor_panel_colors();
    if view != View::Zoom && theme.background.r < 0.5 {
        fill = Color::rgba_u8(39, 39, 42, 1.0);
    } else if view == View::Zoom {
        fill = theme.popover;
        if theme.background.r < 0.5 {
            fill = Color::rgba_u8(20, 20, 20, 1.0);
        }
    }
    if view == View::Layers {
        let canvas = host_canvas_geometry::usable_canvas_rect(state, w, h);
        // Dim artwork toward the canvas color, not toward black. This
        // leaves the empty backdrop unchanged while highlighting a result.
        let (surface_color, _) = crate::widgets::canvas_viewport_background::resolve(state, &theme);
        backend.save();
        backend.clip_rect(canvas);
        backend.fill_rect(canvas, surface_color.with_alpha(0.60));
        if let Some(Row {
            action: Action::SelectLayer(id),
            ..
        }) = surface.rows.get(nav.active)
        {
            if let Some(hit) = layer_screen_rect(state, scene, id) {
                backend.stroke_rect(hit, Color::rgba_u8(68, 145, 255, 1.0), 1.5);
            }
        }
        backend.restore();
    }
    let card = surface.card;
    let radius = if view == View::Zoom { 8.0 } else { 14.0 };
    let composite = motion.opacity < 1.0;
    if composite {
        let expanded = Rect {
            origin: card.origin - Point2D::splat(28.0),
            size: card.size + Point2D::splat(56.0),
        };
        backend.push_composite_layer(
            surface.present_rect(expanded, motion),
            motion.opacity,
            ImageBlendMode::Normal,
        );
    }
    backend.save();
    if motion.y_shift != 0.0 {
        backend.translate(Point2D::new(0.0, motion.y_shift));
    }
    if motion.scale < 1.0 {
        backend.scale(Point2D::splat(motion.scale), surface.pivot());
    }
    if view == View::Commands {
        backend.fill_drop_shadow(
            Rect {
                origin: card.origin + Point2D::new(0.0, 10.0),
                ..card
            },
            radius,
            24.0,
            Color::BLACK.with_alpha(0.31),
        );
    }
    backend.fill_round_rect(card, radius, fill);
    backend.stroke_round_rect(card, radius, border, 1.0);
    backend.clip_round_rect(card, radius);
    let mut cx = PaintCx { backend };
    if view != View::Zoom {
        paint_header(&mut cx, state, &theme, &surface, border, now);
    }
    cx.backend.save();
    cx.backend.clip_rect(surface.body);
    if surface.rows.is_empty() {
        paint_empty(&mut cx, state, &theme, &surface);
    }
    for &(group, rect) in &surface.headings {
        let rect = surface.scrolled(rect);
        if rect.origin.y + rect.size.y > surface.body.origin.y
            && rect.origin.y < surface.body.origin.y + surface.body.size.y
        {
            draw_text(
                &mut cx,
                group.label(state),
                rect.origin.x,
                baseline(rect, 11.0),
                theme.muted_foreground,
                11.0,
            );
        }
    }
    for (i, row) in surface.rows.iter().enumerate() {
        if surface.visible_row_rect(i).is_some() {
            paint_row(
                &mut cx,
                &theme,
                view,
                surface.row_rect(i),
                row,
                nav.active == i && row.enabled(),
            );
        }
    }
    if surface.offset > 0.0 && surface.max_offset > 0.0 && surface.body.size.y > 0.0 {
        let height = surface.body.size.y;
        let thumb = (height * height / (height + surface.max_offset))
            .max(12.0)
            .min(height);
        let y = surface.body.origin.y + (height - thumb) * surface.offset / surface.max_offset;
        cx.backend.fill_round_rect(
            Rect::xywh(card.origin.x + card.size.x - 4.0, y, 2.0, thumb),
            1.0,
            theme.muted_foreground.with_alpha(0.45),
        );
    }
    cx.backend.restore();
    cx.backend.restore();
    if composite {
        cx.backend.restore();
    }
}

fn paint_header(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    surface: &Surface,
    border: Color,
    now: u64,
) {
    let nav = &state.editor_ui.editor_navigation;
    let input = surface.input_rect();
    let card = surface.card;
    let commands = surface.view == View::Commands;
    let font = if commands { 14.0 } else { 12.0 };
    draw_icon(
        cx.backend,
        Icon::Search,
        Point2D::new(
            card.origin.x + 16.0,
            input.origin.y + (input.size.y - 16.0) * 0.5,
        ),
        16.0,
        theme.muted_foreground,
        1.4,
    );
    if !commands {
        let close = surface.close_rect();
        draw_icon(
            cx.backend,
            Icon::Close,
            close.origin + Point2D::splat(7.0),
            14.0,
            theme.muted_foreground,
            1.4,
        );
        if !surface.rows.is_empty() {
            let count = format!(
                "{} of {}",
                nav.active.min(surface.rows.len() - 1) + 1,
                surface.rows.len()
            );
            let width = text_metrics::measure_chrome(cx.backend, &count, 11.0);
            draw_text(
                cx,
                &count,
                close.origin.x - width - 5.0,
                baseline(input, 11.0),
                theme.muted_foreground,
                11.0,
            );
        }
    }
    let key = if commands {
        "editorRail.searchActions"
    } else {
        "editorRail.findLayers"
    };
    paint_text_input_view(
        cx,
        theme,
        &nav.input,
        input,
        font,
        0.0,
        baseline(input, font),
        now,
        t(state, key),
        nav.view.is_some(),
    );
    cx.backend.fill_rect(
        Rect::xywh(card.origin.x, surface.body.origin.y, card.size.x, 1.0),
        border,
    );
}

fn paint_empty(cx: &mut PaintCx<'_>, state: &EditorState, theme: &Theme, surface: &Surface) {
    let label = match (
        surface.view,
        state
            .editor_ui
            .editor_navigation
            .input
            .text()
            .trim()
            .is_empty(),
    ) {
        (View::Layers, true) => "editorRail.layerSearchHelp",
        (View::Layers, false) => "editorRail.noLayersMatch",
        _ => "editorRail.noActionsMatch",
    };
    let area = Rect::xywh(
        surface.body.origin.x,
        surface.body.origin.y,
        surface.body.size.x,
        60.0,
    );
    let text = text_metrics::fit_chrome(
        cx.backend,
        t(state, label),
        (area.size.x - EDGE * 2.0).max(0.0),
        12.0,
    );
    let width = text_metrics::measure_chrome(cx.backend, &text, 12.0);
    draw_text(
        cx,
        &text,
        area.origin.x + ((area.size.x - width) * 0.5).max(EDGE),
        baseline(area, 12.0),
        theme.muted_foreground,
        12.0,
    );
}

fn paint_row(cx: &mut PaintCx<'_>, theme: &Theme, view: View, rect: Rect, row: &Row, active: bool) {
    let is_zoom = view == View::Zoom;
    if active {
        let fill = if is_zoom {
            theme.row_selected
        } else {
            Color::rgba_u8(56, 127, 248, 1.0)
        };
        cx.backend
            .fill_round_rect(rect, if is_zoom { 5.0 } else { 8.0 }, fill);
    }
    let font = if view == View::Commands { 13.0 } else { 12.0 };
    let ink = if active && !is_zoom {
        Color::WHITE
    } else if row.enabled() {
        theme.foreground
    } else {
        theme.muted_foreground
    };
    let mut x = rect.origin.x + if view == View::Commands { 10.0 } else { EDGE };
    if let Some(icon) = row.icon {
        draw_icon(
            cx.backend,
            icon,
            Point2D::new(x, rect.origin.y + (rect.size.y - 15.0) * 0.5),
            15.0,
            ink,
            1.35,
        );
        x += 25.0;
    }
    let right = rect.origin.x + rect.size.x - if is_zoom { EDGE } else { 10.0 };
    let label_right = if is_zoom || (view == View::Commands && row.enabled()) {
        paint_shortcut(cx, theme, rect, row.hint, right, active, is_zoom)
    } else {
        let hint = row.disabled_reason.unwrap_or(row.hint);
        let width = text_metrics::measure_chrome(cx.backend, hint, 10.0);
        if !hint.is_empty() && width <= rect.size.x * 0.43 {
            draw_text(
                cx,
                hint,
                right - width,
                baseline(rect, 10.0),
                theme.muted_foreground,
                10.0,
            );
            right - width - EDGE
        } else {
            right
        }
    };
    let label = layer_panel_paint::truncate_to_fit_measured(
        cx.backend,
        &row.label,
        font,
        (label_right - x).max(0.0),
    );
    draw_text(cx, &label, x, baseline(rect, font), ink, font);
}

fn paint_shortcut(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    hint: &str,
    mut right: f32,
    active: bool,
    is_zoom: bool,
) -> f32 {
    let min_width = if is_zoom { 160.0 } else { 178.0 };
    if hint.is_empty() || rect.size.x < min_width {
        return right;
    }
    for part in hint.rsplit('+') {
        let key = match part {
            "Shift" => "⇧",
            "Mod" if is_zoom => "⌘",
            "Plus" => "+",
            _ => part,
        };
        let width = text_metrics::measure_chrome(cx.backend, key, 10.0);
        let chip_width = (width + 8.0).max(18.0);
        let chip = Rect::xywh(
            right - chip_width,
            rect.origin.y + (rect.size.y - 18.0) * 0.5,
            chip_width,
            18.0,
        );
        cx.backend.fill_round_rect(
            chip,
            4.0,
            if active {
                Color::WHITE.with_alpha(0.22)
            } else {
                theme.button_hover
            },
        );
        draw_text(
            cx,
            key,
            chip.origin.x + (chip.size.x - width) * 0.5,
            baseline(chip, 10.0),
            if active {
                Color::WHITE
            } else {
                theme.muted_foreground
            },
            10.0,
        );
        right -= chip_width + 4.0;
    }
    right - 4.0
}

fn baseline(rect: Rect, size: f32) -> f32 {
    jian_widgets::centered_text_baseline_y(rect, size)
}

fn draw_text(cx: &mut PaintCx<'_>, text: &str, x: f32, baseline: f32, color: Color, size: f32) {
    let layout = TextLayout::single_run(text, "system-ui", size, color.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(&layout, Point2D::new(x, baseline));
}
