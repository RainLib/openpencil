//! Run Settings visual treatment. All painted targets come from RunLayout.

use op_editor_core::editor_ui_state::run_settings::{RunChildKind, RunControl as Control};
use op_editor_core::EditorState;

use super::super::ai_chat_panel_controls::draw_label;
use super::super::ai_chat_panel_footer::fit_footer_label;
use super::super::editor_state_ext::theme_for;
use super::super::icons::{draw_icon, Icon};
use super::layout::{ChildLayout, Popup, Row, RunLayout};
use super::{model_label, model_selection, models, tr, whole_versions};
use crate::widgets::PaintCx;
use crate::{Color, ImageBlendMode, Point2D, Rect, RenderBackend, TextLayout, Theme};

pub(super) fn draw(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    layout: &RunLayout,
    now: u64,
) {
    let theme = palette(state);
    animate(backend, layout.root, |backend| {
        root(backend, state, layout, &theme)
    });
    if let Some(child) = &layout.child {
        animate(backend, child.popup, |backend| {
            menu(backend, state, child, &theme, now)
        });
    }
}

fn palette(state: &EditorState) -> Theme {
    let mut theme = theme_for(&state.editor_ui);
    if theme.background.r < 0.5 && !state.editor_ui.workspace.active {
        theme.card = Color::rgb_u8(39, 39, 42);
        theme.muted = Color::rgb_u8(61, 61, 64);
        theme.muted_foreground = Color::rgb_u8(161, 161, 170);
        theme.border = Color::rgb_u8(82, 82, 91);
        theme.input = Color::rgb_u8(32, 32, 35);
        theme.secondary = Color::rgb_u8(46, 46, 50);
        theme.row_selected = Color::rgb_u8(63, 63, 70);
    }
    theme
}

fn animate(
    backend: &mut dyn RenderBackend,
    popup: Popup,
    draw: impl FnOnce(&mut dyn RenderBackend),
) {
    if popup.alpha <= 0.0 {
        return;
    }
    let moving = popup.alpha < 1.0;
    if moving {
        backend.save();
        backend.scale(Point2D::splat(popup.scale()), popup.pivot);
        let p = popup.rect.origin - Point2D::splat(2.0);
        let d = popup.rect.size + Point2D::splat(4.0);
        backend.push_composite_layer(
            Rect { origin: p, size: d },
            popup.alpha,
            ImageBlendMode::Normal,
        );
    }
    draw(backend);
    if moving {
        backend.restore();
        backend.restore();
    }
}

fn root(backend: &mut dyn RenderBackend, state: &EditorState, layout: &RunLayout, theme: &Theme) {
    let rect = layout.root.rect;
    let d = layout.density;
    backend.fill_round_rect(rect, 14.0, theme.card);
    backend.stroke_round_rect(rect, 14.0, theme.input, 1.0);
    backend.save();
    backend.clip_round_rect(rect, 14.0);
    let mut cx = PaintCx { backend };
    let pad = 13.0_f32.min(rect.size.x * 0.06);
    let x = rect.origin.x + pad;
    let y = rect.origin.y;
    let w = rect.size.x - pad * 2.0;
    heading(
        &mut cx,
        tr(state, "ai.team.parallel"),
        theme.foreground,
        Point2D::new(x, y + 25.5 * d),
        w,
    );
    for row in &layout.rows {
        root_row(&mut cx, state, theme, *row);
    }
    let explore = layout.find(Control::Explore);
    let ey = explore.map_or(y, |row| row.rect.origin.y - 150.0 * d);
    cx.backend.stroke_line(
        Point2D::new(x, ey + 132.5 * d),
        Point2D::new(x + w, ey + 132.5 * d),
        theme.input,
        1.0,
    );
    let span = explore.map_or(w, |r| (r.rect.origin.x - x - 6.0).max(0.0));
    heading(
        &mut cx,
        tr(state, "ai.team.sequential"),
        theme.foreground,
        Point2D::new(x, ey + 156.0 * d),
        span,
    );
    let count = state.chat.sequential_exploration_count();
    let available = if count != 0 {
        super::exploration_allowed(state, count)
    } else {
        super::exploration_allowed(state, 2)
    };
    label(
        &mut cx,
        tr(
            state,
            if available {
                "ai.team.explorationHint"
            } else {
                "ai.team.sequentialUnavailable"
            },
        ),
        11.0,
        theme.muted_foreground,
        x,
        ey + 175.5 * d,
        span,
    );
    cx.backend.restore();
}

fn main_display(state: &EditorState) -> String {
    state.chat.selected_model_entry().map_or_else(
        || tr(state, "ai.team.providerDefault").into(),
        super::entry_label,
    )
}

fn root_row(cx: &mut PaintCx<'_>, state: &EditorState, theme: &Theme, row: Row) {
    let Row {
        control,
        rect,
        enabled,
    } = row;
    let run = &state.editor_ui.run_settings;
    let has_child = run.child.is_some_and(|c| c.kind.opener() == control);
    let current = whole_versions(state);
    let selected = match control {
        Control::Iteration(mode) => enabled && state.chat.iteration_mode == mode,
        _ if state.chat.sequential_exploration_count() != 0 => false,
        _ => match control {
            Control::Count(n) => n == state.chat.agent_team_size,
            Control::SplitScreens => !current,
            Control::WholeVersions => current,
            _ => false,
        },
    };
    let color = if enabled {
        theme.foreground
    } else {
        theme.muted_foreground.with_alpha(0.65)
    };
    let model_row = matches!(control, Control::Version(_));
    let hovered = enabled && run.hover == Some(control);
    if selected
        || hovered
        || has_child
        || matches!(control, Control::Explore | Control::ResetModels)
    {
        cx.backend.fill_round_rect(
            rect,
            8.0,
            if selected {
                theme.muted
            } else if has_child || enabled && run.hover == Some(control) {
                theme.button_hover
            } else {
                theme.secondary
            },
        );
    }
    if !model_row {
        cx.backend.stroke_round_rect(
            rect,
            8.0,
            if selected {
                theme.muted
            } else {
                theme.border.with_alpha(if enabled { 1.0 } else { 0.55 })
            },
            1.0,
        );
    }
    let mid = rect.origin + rect.size * 0.5;
    match control {
        Control::Count(n) => {
            if selected && rect.size.x >= 32.0 {
                draw_icon(
                    cx.backend,
                    Icon::Rocket,
                    Point2D::new(mid.x - 12.0, mid.y - 7.0),
                    14.0,
                    color,
                    1.3,
                );
                draw_label(cx, &n.to_string(), 11.0, color, mid.x + 7.0, mid.y + 4.0);
            } else {
                center(cx, &n.to_string(), 11.0, color, rect);
            }
        }
        Control::SplitScreens | Control::WholeVersions => {
            let (title, hint) = if control == Control::SplitScreens {
                (
                    tr(state, "ai.team.divide"),
                    tr(state, "ai.team.divideHint").into(),
                )
            } else if !enabled {
                (
                    tr(state, "ai.team.versions"),
                    tr(state, "ai.team.onlineHint").into(),
                )
            } else if current && super::model_scope(state).is_none() {
                (
                    tr(state, "ai.team.versions"),
                    op_i18n::translate_with(
                        state.editor_ui.effective_locale(),
                        "ai.team.sharedModel",
                        &[("model", &main_display(state))],
                    ),
                )
            } else {
                (
                    tr(state, "ai.team.versions"),
                    tr(state, "ai.team.versionsHint").into(),
                )
            };
            label(
                cx,
                title,
                11.0,
                color,
                rect.origin.x + 9.0,
                rect.origin.y + rect.size.y * 0.38,
                rect.size.x - 18.0,
            );
            label(
                cx,
                &hint,
                11.0,
                theme.muted_foreground,
                rect.origin.x + 9.0,
                rect.origin.y + rect.size.y * 0.74,
                rect.size.x - 18.0,
            );
        }
        Control::Explore | Control::Version(_) => {
            let text = match control {
                Control::Version(slot) => format!(
                    "{} · {}",
                    op_editor_core::variant_letter(slot),
                    model_label(state, slot)
                ),
                _ => super::exploration_label(state, state.chat.sequential_exploration_count()),
            };
            label(
                cx,
                &text,
                11.0,
                color,
                rect.origin.x + 9.0,
                mid.y + 4.0,
                rect.size.x - 25.0,
            );
            if rect.size.x > 24.0
                && (!model_row || hovered || has_child || run.focus == Some(control))
            {
                draw_icon(
                    cx.backend,
                    Icon::ChevronDown,
                    Point2D::new(rect.origin.x + rect.size.x - 17.0, mid.y - 6.0),
                    12.0,
                    theme.muted_foreground,
                    1.3,
                );
            }
        }
        Control::ResetModels => {
            label(
                cx,
                tr(state, "ai.team.resetVersionModels"),
                11.0,
                color,
                rect.origin.x + 8.0,
                mid.y + 4.0,
                (rect.size.x - 16.0).max(0.0),
            );
        }
        Control::Iteration(mode) => center(cx, tr(state, mode.key()), 11.0, color, rect),
        _ => {}
    }
    if run.keyboard_focus && run.focus == Some(control) {
        crate::workspace_accessibility::paint_focus(cx.backend, rect, 8.0, theme);
    }
}

fn menu(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    child: &ChildLayout,
    theme: &Theme,
    now: u64,
) {
    let rect = child.popup.rect;
    backend.fill_round_rect(rect, 9.0, theme.card);
    backend.stroke_round_rect(rect, 9.0, theme.input, 1.0);
    backend.save();
    backend.clip_round_rect(rect, 9.0);
    let run = &state.editor_ui.run_settings;
    let list = matches!(child.kind, RunChildKind::Version(_)).then(|| models(state));
    let selected = if let RunChildKind::Version(slot) = child.kind {
        model_selection(state, slot)
    } else {
        None
    };
    let mut cx = PaintCx { backend };
    for &Row {
        control,
        rect,
        enabled,
    } in &child.rows
    {
        let center_y = rect.origin.y + rect.size.y * 0.5;
        let marked = match control {
            Control::ExploreOption(n) => {
                n == state.chat.sequential_exploration_count().saturating_sub(1)
            }
            Control::Model(index) => selected == Some(index),
            _ => false,
        };
        let focused = run.focus == Some(control);
        if marked || (enabled && (focused || run.hover == Some(control))) {
            cx.backend.fill_round_rect(rect, 6.0, theme.row_selected);
        }
        let full_rect = rect;
        let content = match control {
            Control::Search => {
                cx.backend.stroke_round_rect(
                    rect,
                    6.0,
                    if focused { theme.primary } else { theme.border },
                    1.0,
                );
                if run.search.text().is_empty() {
                    tr(state, "ai.searchModels").into()
                } else {
                    run.search.text().into()
                }
            }
            Control::ExploreOption(0) => tr(state, "ai.team.off").into(),
            Control::ExploreOption(n) => n.to_string(),
            Control::Model(index) => list
                .as_ref()
                .and_then(|models| models.iter().find(|row| row.index == index))
                .map_or(String::new(), |row| row.label.clone()),
            _ => String::new(),
        };
        if focused && run.keyboard_focus && control != Control::Search {
            crate::workspace_accessibility::paint_focus(cx.backend, rect, 6.0, theme);
        }
        let color = if enabled {
            theme.foreground
        } else {
            theme.muted_foreground.with_alpha(0.60)
        };
        let text = label(
            &mut cx,
            &content,
            11.0,
            color,
            rect.origin.x + 8.0,
            center_y + 4.0,
            rect.size.x - if marked { 30.0 } else { 16.0 },
        );
        if marked {
            draw_icon(
                cx.backend,
                Icon::Check,
                Point2D::new(rect.origin.x + rect.size.x - 20.0, center_y - 6.0),
                12.0,
                color,
                1.4,
            );
        }
        if focused && control == Control::Search && run.search.caret_visible(now) {
            let width = cx.backend.measure_text_family(&text, 11.0, "system-ui");
            let x = (full_rect.origin.x
                + 8.0
                + if run.search.text().is_empty() {
                    0.0
                } else {
                    width
                })
            .min(full_rect.origin.x + full_rect.size.x - 6.0);
            cx.backend
                .fill_rect(Rect::xywh(x, center_y - 7.0, 1.0, 14.0), theme.foreground);
        }
    }
    if list.as_ref().is_some_and(Vec::is_empty) {
        label(
            &mut cx,
            tr(state, "ai.team.noMatchingModels"),
            11.0,
            theme.muted_foreground,
            rect.origin.x + 9.0,
            rect.origin.y + 56.0,
            rect.size.x - 18.0,
        );
    }
    cx.backend.restore();
}

fn heading(cx: &mut PaintCx<'_>, text: &str, color: Color, point: Point2D, width: f32) {
    let text = fit_footer_label(cx.backend, text, 12.0, width.max(0.0));
    let text = TextLayout::single_run(&text, "system-ui", 12.0, color.to_jian(), Point2D::ZERO)
        .with_font_weight(650);
    cx.backend.draw_text(&text, point);
}

fn label(
    cx: &mut PaintCx<'_>,
    text: &str,
    size: f32,
    color: crate::Color,
    x: f32,
    y: f32,
    width: f32,
) -> String {
    let text = fit_footer_label(cx.backend, text, size, width.max(0.0));
    draw_label(cx, &text, size, color, x, y);
    text
}

fn center(cx: &mut PaintCx<'_>, text: &str, size: f32, color: crate::Color, rect: Rect) {
    let text = fit_footer_label(cx.backend, text, size, (rect.size.x - 6.0).max(0.0));
    let tw = cx.backend.measure_text_family(&text, size, "system-ui");
    draw_label(
        cx,
        &text,
        size,
        color,
        rect.origin.x + (rect.size.x - tw) * 0.5,
        rect.origin.y + rect.size.y * 0.5 + 4.0,
    );
}
