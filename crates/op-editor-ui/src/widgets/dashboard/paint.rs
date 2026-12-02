use op_editor_core::{
    editor_ui_state::dashboard::{DashboardTab as Tab, DashboardTarget as Target},
    EditorState,
};

use super::layout::{label, scale_rect, Control, DashboardLayout};
use crate::widgets::{draw_icon, editor_state_ext::theme_for, text_metrics, Icon, PaintCx};
use crate::{Color, ImageBlendMode, Point2D, Rect, TextLayout, Theme};

const RADIUS: f32 = 10.0;

pub fn paint(cx: &mut PaintCx<'_>, state: &mut EditorState, w: f32, h: f32, now_ms: u64) {
    state.editor_ui.home.dashboard.begin_frame(now_ms);
    let Some(motion) = super::input::input_motion(state, now_ms) else {
        return;
    };
    let ui = &state.editor_ui;
    let dashboard = &ui.home.dashboard;
    let layout = DashboardLayout::new(state, w, h);
    if layout.panel.size.x <= 0.0 || layout.panel.size.y <= 0.0 {
        return;
    }
    let theme = dashboard_theme(theme_for(ui));
    cx.backend.fill_rect(
        Rect::xywh(0.0, 0.0, w, h),
        Color::rgba_u8(0, 0, 0, motion.opacity * 0.56),
    );
    let pivot = layout.panel.origin + layout.panel.size * 0.5;
    let composite = motion.opacity < 1.0;
    if composite {
        cx.backend.push_composite_layer(
            scale_rect(layout.panel, pivot, motion.scale),
            motion.opacity,
            ImageBlendMode::Normal,
        );
    }
    cx.backend.save();
    if motion.scale < 1.0 {
        cx.backend.scale(Point2D::splat(motion.scale), pivot);
    }
    cx.backend
        .fill_round_rect(layout.panel, RADIUS, theme.popover);
    cx.backend
        .stroke_round_rect(layout.panel, RADIUS, theme.border, 1.0);
    cx.backend.clip_round_rect(layout.panel, RADIUS);
    text(
        cx,
        "Dashboard",
        Rect::xywh(
            layout.body.origin.x,
            layout.panel.origin.y,
            layout.panel.size.x * 0.5,
            layout.header,
        ),
        15.0,
        theme.foreground,
        false,
    );
    for control in layout.controls.iter().filter(|c| c.pinned) {
        paint_control(cx, state, &theme, *control);
    }
    cx.backend.save();
    cx.backend.clip_rect(layout.body);
    let hero = layout.hero;
    cx.backend.fill_round_rect(hero, 16.0, theme.muted);
    cx.backend.stroke_round_rect(hero, 16.0, theme.border, 1.0);
    text(
        cx,
        "Start with a local file or template",
        Rect::xywh(
            hero.origin.x + 12.0,
            hero.origin.y + 7.0,
            (hero.size.x - 24.0).max(0.0),
            24.0,
        ),
        14.0,
        theme.foreground,
        true,
    );
    text(
        cx,
        "Studio is still available for your prompts and projects.",
        Rect::xywh(
            hero.origin.x + 12.0,
            hero.origin.y + 29.0,
            (hero.size.x - 24.0).max(0.0),
            22.0,
        ),
        12.0,
        theme.muted_foreground,
        true,
    );
    text(
        cx,
        "Files",
        Rect::xywh(layout.body.origin.x, layout.files_y, 50.0, 28.0),
        14.0,
        theme.foreground,
        false,
    );
    if dashboard.tab != Tab::Recents || ui.recent_files.is_empty() {
        paint_empty(cx, &theme, layout.empty, dashboard.tab);
    }
    for control in layout
        .controls
        .iter()
        .filter(|c| !c.pinned && layout.visible(**c))
    {
        paint_control(cx, state, &theme, *control);
    }
    cx.backend.restore();
    if layout.max_scroll > 0.0 && layout.body.size.y > 0.0 {
        let body_h = layout.body.size.y;
        let thumb =
            (body_h * body_h / (body_h + layout.max_scroll)).clamp(18.0_f32.min(body_h), body_h);
        let thumb_y = layout.body.origin.y + (body_h - thumb) * layout.offset / layout.max_scroll;
        cx.backend.fill_round_rect(
            Rect::xywh(
                layout.panel.origin.x + layout.panel.size.x - 7.0,
                thumb_y,
                3.0,
                thumb,
            ),
            2.0,
            theme.muted_foreground,
        );
    }
    cx.backend.restore();
    if composite {
        cx.backend.restore();
    }
}

fn dashboard_theme(mut theme: Theme) -> Theme {
    if theme.background.r < 0.5 {
        // Dark surfaces sampled from the public Dashboard state. Keep them
        // local to this modal and retain the regular light-theme tokens.
        theme.popover = Color::rgba_u8(20, 20, 20, 1.0);
        theme.muted = Color::rgba_u8(39, 39, 42, 1.0);
        theme.card = Color::rgba_u8(24, 24, 27, 1.0);
        theme.secondary = Color::rgba_u8(28, 28, 30, 1.0);
    }
    theme
}

fn text(cx: &mut PaintCx<'_>, value: &str, rect: Rect, size: f32, color: Color, centered: bool) {
    if rect.size.x <= 0.0 {
        return;
    }
    let value = text_metrics::fit_chrome(cx.backend, value, rect.size.x, size);
    let width = if centered {
        text_metrics::measure_chrome(cx.backend, &value, size)
    } else {
        rect.size.x
    };
    let at = Point2D::new(
        rect.origin.x + (rect.size.x - width) * 0.5,
        jian_widgets::centered_text_baseline_y(rect, size),
    );
    let typography = TextLayout::single_run(
        &value,
        text_metrics::CHROME_FONT_FAMILY,
        size,
        color.to_jian(),
        Point2D::ZERO,
    );
    cx.backend.draw_text(&typography, at);
}

fn paint_empty(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, tab: Tab) {
    cx.backend.stroke_round_rect(rect, 10.0, theme.border, 1.0);
    let (title, detail) = match tab {
        Tab::Recents => (
            "No recent files yet",
            "Files registered in this host's recent history appear here.",
        ),
        Tab::Drafts => (
            "No connected draft library",
            "Open a saved draft as a local file.",
        ),
        Tab::DesignSystems => (
            "No design system library connected",
            "Local templates remain available above.",
        ),
    };
    for (value, y, color) in [
        (title, -13.0, theme.foreground),
        (detail, 12.0, theme.muted_foreground),
    ] {
        text(
            cx,
            value,
            Rect::xywh(
                rect.origin.x + 8.0,
                rect.origin.y + rect.size.y * 0.5 + y - 10.0,
                rect.size.x - 16.0,
                20.0,
            ),
            12.0,
            color,
            true,
        );
    }
}

fn paint_control(cx: &mut PaintCx<'_>, state: &EditorState, theme: &Theme, c: Control) {
    let dashboard = &state.editor_ui.home.dashboard;
    let hovered = dashboard.hover == Some(c.target);
    let focused = dashboard.focus == Some(c.target);
    let active = match c.target {
        Target::Tab(tab) => dashboard.tab == tab,
        Target::Grid => !dashboard.list,
        Target::List => dashboard.list,
        _ => false,
    };
    if let Target::Recent(index) = c.target {
        if let Some(recent) = state.editor_ui.recent_files.get(index) {
            paint_recent(
                cx,
                theme,
                c.rect,
                recent.file_name(),
                dashboard.list,
                hovered,
            );
        }
    } else {
        let primary = c.target == Target::New;
        let neutral = matches!(c.target, Target::Close | Target::Tab(_));
        let chip = matches!(c.target, Target::Tab(_) | Target::Templates(_));
        if primary || hovered || active || !neutral {
            let fill = if primary {
                theme.foreground
            } else if hovered || active {
                theme.button_hover
            } else {
                theme.muted
            };
            cx.backend
                .fill_round_rect(c.rect, if chip { 14.0 } else { 7.0 }, fill);
        }
        if !neutral && !primary && !matches!(c.target, Target::Grid | Target::List) {
            cx.backend
                .stroke_round_rect(c.rect, if chip { 14.0 } else { 7.0 }, theme.border, 1.0);
        }
        if let Some(icon) = match c.target {
            Target::Close => Some(Icon::Close),
            Target::Grid => Some(Icon::LayoutGrid),
            Target::List => Some(Icon::AlignLeft),
            _ => None,
        } {
            let side = c.rect.size.x.min(c.rect.size.y).min(14.0);
            draw_icon(
                cx.backend,
                icon,
                c.rect.origin + (c.rect.size - Point2D::splat(side)) * 0.5,
                side,
                theme.muted_foreground,
                1.6,
            );
        } else {
            let label = if primary {
                "+ New File"
            } else {
                label(c.target)
            };
            text(
                cx,
                label,
                Rect::xywh(
                    c.rect.origin.x + 3.0,
                    c.rect.origin.y,
                    c.rect.size.x - 6.0,
                    c.rect.size.y,
                ),
                12.0,
                if primary {
                    theme.background
                } else {
                    theme.foreground
                },
                true,
            );
        }
    }
    if focused {
        cx.backend.stroke_round_rect(c.rect, 7.0, theme.ring, 1.0);
    }
}

fn paint_recent(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    name: &str,
    list: bool,
    hovered: bool,
) {
    let fill = if hovered {
        theme.button_hover
    } else {
        theme.card
    };
    cx.backend.fill_round_rect(rect, 10.0, fill);
    cx.backend.stroke_round_rect(rect, 10.0, theme.border, 1.0);
    cx.backend.save();
    cx.backend.clip_round_rect(rect, 10.0);
    let preview_h = if list {
        rect.size.y
    } else {
        rect.size.y - 55.0
    };
    let icon = if list { 17.0 } else { 34.0 };
    let icon_x = if list {
        12.0
    } else {
        (rect.size.x - icon) * 0.5
    };
    draw_icon(
        cx.backend,
        Icon::FileText,
        rect.origin + Point2D::new(icon_x, (preview_h - icon) * 0.5),
        icon,
        theme.muted_foreground,
        1.1,
    );
    if list {
        text(
            cx,
            name,
            Rect::xywh(
                rect.origin.x + 40.0,
                rect.origin.y,
                rect.size.x - 52.0,
                rect.size.y,
            ),
            12.0,
            theme.foreground,
            false,
        );
    } else {
        cx.backend.fill_rect(
            Rect::xywh(rect.origin.x, rect.origin.y + preview_h, rect.size.x, 55.0),
            theme.secondary,
        );
        text(
            cx,
            name,
            Rect::xywh(
                rect.origin.x + 12.0,
                rect.origin.y + preview_h + 5.0,
                rect.size.x - 24.0,
                24.0,
            ),
            13.0,
            theme.foreground,
            false,
        );
        text(
            cx,
            "Local file",
            Rect::xywh(
                rect.origin.x + 12.0,
                rect.origin.y + preview_h + 29.0,
                rect.size.x - 24.0,
                16.0,
            ),
            11.0,
            theme.muted_foreground,
            false,
        );
    }
    cx.backend.restore();
}
