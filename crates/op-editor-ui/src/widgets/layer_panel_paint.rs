//! Paint helpers + small leaf utilities for `LayerPanel`,
//! extracted to keep `layer_panel.rs` under the 800-line cap.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel_text_input::paint_text_input_view_value;
use crate::widgets::{PaintCx, WidgetId};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};
use jian_core::text_input::TextInputState;

use super::layer_panel::{LayerItem, LayerPanel};
use super::layer_panel_metrics::{
    add_page_target, delete_page_target, glyph_rect_in, layer_action_targets, layer_drag_target,
    layer_node_icon_x, LayerPanelMetrics,
};
use super::layer_panel_walkers::{
    visible_row_range, LayerRegions, LayerScrollSnapshot, WORKBENCH_TREE_TOP,
};
use super::sidebar_navigation_chrome::{self, SidebarColors};
use op_editor_core::SelectionState;
use std::rc::Rc;

pub(super) const ROW_FONT: f32 = 13.0;

const DESKTOP_DROP_GUIDE: Color = Color {
    r: 64.0 / 255.0,
    g: 115.0 / 255.0,
    b: 229.0 / 255.0,
    a: 1.0,
};

pub(super) fn paint_drop_indicator(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    panel: &LayerPanel,
    drop: &super::layer_panel::DropTarget,
) {
    use super::layer_panel::DropPosition;
    let metrics = panel.metrics;
    match drop.position {
        DropPosition::Before | DropPosition::After => {
            let (left, right, height, color) = if metrics.touch {
                (
                    metrics.row_pad_x,
                    metrics.row_pad_x,
                    2.0,
                    panel.theme.primary,
                )
            } else {
                if let Some(outline) = sibling_parent_outline(panel, rect, &drop.anchor) {
                    cx.backend
                        .stroke_round_rect(outline, 4.0, DESKTOP_DROP_GUIDE, 1.0);
                }
                (4.0, 2.0, 1.0, DESKTOP_DROP_GUIDE)
            };
            let line = Rect::xywh(
                rect.origin.x + left,
                drop.indicator_y - height * 0.5,
                (rect.size.x - left - right).max(0.0),
                height,
            );
            cx.backend.fill_rect(line, color);
        }
        DropPosition::Into => {
            let outline = Rect::xywh(
                rect.origin.x + 6.0,
                drop.indicator_y + 2.0,
                rect.size.x - 12.0,
                metrics.layer_row_height - 4.0,
            );
            cx.backend
                .stroke_round_rect(outline, 6.0, panel.theme.primary, 1.5);
        }
    }
}

/// An insertion on a nested row belongs to that row's visible parent,
/// including when the last child shares an edge with the next root.
fn sibling_parent_outline(
    panel: &LayerPanel,
    rect: Rect,
    anchor: &op_editor_core::NodeId,
) -> Option<Rect> {
    let index = panel.items.iter().position(|row| &row.node_id == anchor)?;
    let depth = panel.items[index].depth.checked_sub(1)?;
    let parent = panel.items[..index]
        .iter()
        .rposition(|row| row.depth == depth)?;
    let regions = panel.regions(rect);
    let row_height = panel.metrics.layer_row_height;
    let top = regions.layers_rows_top - regions.layers.offset + parent as f32 * row_height;
    Some(Rect::xywh(
        rect.origin.x + 7.5,
        top + 0.5,
        (rect.size.x - 15.0).max(0.0),
        (row_height - 1.0).max(0.0),
    ))
}

pub(super) fn paint_pages(cx: &mut PaintCx<'_>, panel: &LayerPanel, rect: Rect, r: &LayerRegions) {
    let mut y = r.pages_header_y;

    // Pages section header.
    paint_section_header_with_metrics(
        cx,
        &panel.theme,
        rect.origin.x,
        y,
        rect.size.x,
        panel.pages_label,
        panel.metrics,
    );
    // "+" add-page affordance, top-right of header row.
    let plus = glyph_rect_in(
        add_page_target(rect, y, panel.metrics),
        panel.metrics.glyph_size,
    );
    draw_icon(
        cx.backend,
        Icon::Plus,
        plus.origin,
        panel.metrics.glyph_size,
        panel.theme.muted_foreground,
        1.4,
    );
    // Page rows — clipped + scrolled inside the bounded viewport.
    cx.backend.save();
    cx.backend.clip_rect(Rect {
        origin: Point2D::new(rect.origin.x, r.pages_rows_top),
        size: Point2D::new(rect.size.x, r.pages_view_h),
    });
    for index in visible_row_range(
        panel.pages.len(),
        r.pages.offset,
        r.pages_view_h,
        panel.metrics.page_row_height,
    ) {
        let page = &panel.pages[index];
        y = r.pages_rows_top - r.pages.offset + index as f32 * panel.metrics.page_row_height;
        let row = Rect {
            origin: Point2D::new(rect.origin.x + 6.0, y + 2.0),
            size: Point2D::new(rect.size.x - 12.0, panel.metrics.page_row_height - 4.0),
        };
        let page_hovered = panel.is_page_hovered(index);
        if page.active {
            cx.backend
                .fill_round_rect(row, 6.0, panel.theme.row_selected);
        } else if page_hovered {
            cx.backend
                .fill_round_rect(row, 6.0, panel.theme.button_hover);
        }
        let label_x = row.origin.x + 12.0;
        let delete_target = delete_page_target(rect, y, panel.metrics);
        let label_max_x = if panel.metrics.touch {
            delete_target.origin.x - 4.0
        } else {
            rect.origin.x + rect.size.x - panel.metrics.row_pad_x - 18.0
        };
        let available_w = (label_max_x - label_x).max(0.0);
        if page.renaming {
            paint_rename_input_with_metrics(
                cx,
                &panel.theme,
                panel.rename_input.as_ref().expect("renaming row has input"),
                label_x,
                y + 2.0,
                available_w.max(40.0),
                panel.now_ms,
                panel.metrics,
            );
        } else {
            let display = truncate_to_fit(&page.label, panel.metrics.row_font, available_w);
            let label = TextLayout::single_run(
                &display,
                "system-ui",
                panel.metrics.row_font,
                (if page.active {
                    panel.theme.foreground
                } else {
                    panel.theme.muted_foreground
                })
                .to_jian(),
                Point2D::new(0.0, 0.0),
            );
            let baseline = if panel.metrics.touch {
                jian_widgets::centered_text_baseline_y(row, panel.metrics.row_font)
            } else {
                row.origin.y + 19.0
            };
            cx.backend
                .draw_text(&label, Point2D::new(label_x, baseline));
        }
        // Hover-reveal × delete button on the trailing edge —
        // matches TS page-row hover affordance. Hit-test geometry
        // mirrors the paint exactly.
        if page_hovered || panel.metrics.touch {
            let close = glyph_rect_in(delete_target, panel.metrics.glyph_size);
            draw_icon(
                cx.backend,
                Icon::Close,
                close.origin,
                panel.metrics.glyph_size,
                panel.theme.muted_foreground,
                1.4,
            );
        }
    }
    cx.backend.restore();
}

pub(super) fn paint_layers_header(
    cx: &mut PaintCx<'_>,
    panel: &LayerPanel,
    rect: Rect,
    r: &LayerRegions,
) {
    let y = r.layers_header_y;
    let (boundary, color, min_y) = if panel.metrics.workbench {
        let height = r.layers_rows_top - y - WORKBENCH_TREE_TOP;
        sidebar_navigation_chrome::paint_title(
            cx,
            Rect::xywh(rect.origin.x, y, rect.size.x, height),
            panel.layers_label,
            &panel.theme,
            true,
        );
        (
            r.pages_header_y,
            SidebarColors::new(&panel.theme).divider,
            y + height,
        )
    } else {
        paint_section_header_with_metrics(
            cx,
            &panel.theme,
            rect.origin.x,
            y,
            rect.size.x,
            panel.layers_label,
            panel.metrics,
        );
        (y, panel.theme.border, rect.origin.y)
    };
    let pad = panel.metrics.row_pad_x;
    let divider_y = boundary - panel.metrics.section_gap / 2.0;
    if divider_y >= min_y {
        cx.backend.fill_rect(
            Rect::xywh(
                rect.origin.x + pad,
                divider_y,
                (rect.size.x - pad * 2.0).max(0.0),
                1.0,
            ),
            color,
        );
    }
}

pub(super) fn paint_empty_layers(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    title: &str,
    help: &str,
) {
    let width = (rect.size.x - 28.0).max(0.0);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in help.split_whitespace() {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && cx.backend.measure_text_family(&next, 12.0, "system-ui") > width {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    let x = rect.origin.x + 14.0;
    let mut y =
        rect.origin.y + (rect.size.y - 18.0 * (lines.len() + 1) as f32).max(0.0) / 2.0 + 13.0;
    for (text, color) in std::iter::once((title, theme.foreground)).chain(
        lines
            .iter()
            .map(|line| (line.as_str(), theme.muted_foreground)),
    ) {
        let layout =
            TextLayout::single_run(text, "system-ui", 12.0, color.to_jian(), Point2D::ZERO);
        cx.backend.draw_text(&layout, Point2D::new(x, y));
        y += 18.0;
    }
}
/// Heuristic avg-char-width factor for system-ui at the row font.
/// 0.5 matches the rendered width closely enough that the caret
/// sits flush against the last glyph without a visible gap.
const TEXT_WIDTH_FACTOR: f32 = 0.5;

/// Approx pixel width — heuristic only, no Skia measurement.
pub(super) fn approx_text_width(s: &str, font_size: f32) -> f32 {
    s.chars().count() as f32 * font_size * TEXT_WIDTH_FACTOR
}

/// Truncate `s` to fit `max_w` at `font_size`, with `…` suffix.
pub(super) fn truncate_to_fit(s: &str, font_size: f32, max_w: f32) -> String {
    if approx_text_width(s, font_size) <= max_w {
        return s.to_string();
    }
    let approx_char_w = font_size * TEXT_WIDTH_FACTOR;
    let max_chars = ((max_w / approx_char_w).floor() as usize).saturating_sub(1);
    if max_chars == 0 {
        return "…".to_string();
    }
    let kept: String = s.chars().take(max_chars).collect();
    format!("{}…", kept)
}

pub(super) fn truncate_to_fit_measured(
    backend: &mut dyn RenderBackend,
    s: &str,
    font_size: f32,
    max_w: f32,
) -> String {
    const FONT_FAMILY: &str = "system-ui";
    if backend.measure_text_family(s, font_size, FONT_FAMILY) <= max_w {
        return s.to_string();
    }
    if backend.measure_text_family("…", font_size, FONT_FAMILY) > max_w {
        return "…".to_string();
    }

    let mut boundaries: Vec<usize> = s.char_indices().map(|(byte, _)| byte).collect();
    boundaries.push(s.len());
    let mut low = 0;
    let mut high = boundaries.len() - 1;
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = format!("{}…", &s[..boundaries[mid]]);
        if backend.measure_text_family(&candidate, font_size, FONT_FAMILY) <= max_w {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    format!("{}…", &s[..boundaries[low]])
}

pub(super) fn layer_trailing_icon_xs(row: Rect) -> (f32, f32) {
    let (eye, lock) = layer_action_targets(row, LayerPanelMetrics::DESKTOP);
    (
        glyph_rect_in(eye, LayerPanelMetrics::DESKTOP.trailing_glyph_size)
            .origin
            .x,
        glyph_rect_in(lock, LayerPanelMetrics::DESKTOP.trailing_glyph_size)
            .origin
            .x,
    )
}

pub(super) fn layer_action_gutter_left(row: Rect) -> f32 {
    let (eye_x, _) = layer_trailing_icon_xs(row);
    eye_x - 8.0
}

pub(super) fn layer_action_gutter_left_with_metrics(row: Rect, metrics: LayerPanelMetrics) -> f32 {
    if metrics.touch {
        layer_drag_target(row, metrics)
            .expect("touch rows have a reorder target")
            .origin
            .x
    } else {
        layer_action_gutter_left(row)
    }
}

/// The film mark of an animated row, in the trailing slot while the
/// hover actions are hidden (they take the slot on hover).
pub(super) fn paint_motion_mark(
    cx: &mut PaintCx<'_>,
    item: &super::LayerItem,
    slot: Rect,
    actions_shown: bool,
    color: Color,
) {
    if item.animated && !actions_shown && !item.renaming {
        crate::widgets::icons::draw_icon(
            cx.backend,
            crate::widgets::icons::Icon::Film,
            slot.origin,
            slot.size.x,
            color,
            1.2,
        );
    }
}

/// Six-dot grip centered in the dedicated touch reorder target.
pub(super) fn paint_layer_drag_handle(cx: &mut PaintCx<'_>, target: Option<Rect>, color: Color) {
    let Some(target) = target else { return };
    const DOT: f32 = 3.0;
    const STEP_X: f32 = 8.0;
    const STEP_Y: f32 = 7.0;
    let left = target.origin.x + (target.size.x - DOT - STEP_X) / 2.0;
    let top = target.origin.y + (target.size.y - DOT - STEP_Y * 2.0) / 2.0;
    for row in 0..3 {
        for column in 0..2 {
            cx.backend.fill_round_rect(
                Rect {
                    origin: Point2D::new(left + column as f32 * STEP_X, top + row as f32 * STEP_Y),
                    size: Point2D::new(DOT, DOT),
                },
                DOT / 2.0,
                color,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_layer_action_backing(
    cx: &mut PaintCx<'_>,
    row: Rect,
    metrics: LayerPanelMetrics,
    theme: &Theme,
    selection_fill: Color,
    selected: bool,
    hovered: bool,
    visible: bool,
) {
    if !visible {
        return;
    }
    let gutter_left = layer_action_gutter_left_with_metrics(row, metrics);
    let backing = Rect {
        origin: Point2D::new(gutter_left, row.origin.y),
        size: Point2D::new(row.origin.x + row.size.x - gutter_left, row.size.y),
    };
    cx.backend.fill_rect(backing, theme.card);
    if selected {
        cx.backend.fill_rect(backing, selection_fill);
    } else if hovered {
        cx.backend.fill_rect(backing, theme.button_hover);
    }
}

pub(super) fn layer_content_clip_rect_with_metrics(
    row: Rect,
    renaming: bool,
    metrics: LayerPanelMetrics,
) -> Rect {
    let right_edge = if renaming {
        row.origin.x + row.size.x - 8.0
    } else {
        layer_action_gutter_left_with_metrics(row, metrics)
    };
    Rect {
        origin: row.origin,
        size: Point2D::new((right_edge - row.origin.x).max(0.0), row.size.y),
    }
}

pub(super) fn layer_label_available_width_with_metrics(
    row: Rect,
    label_x: f32,
    horizontal_offset: f32,
    renaming: bool,
    metrics: LayerPanelMetrics,
) -> f32 {
    let screen_label_x = label_x - horizontal_offset;
    let clip = layer_content_clip_rect_with_metrics(row, renaming, metrics);
    let right_edge = clip.origin.x + clip.size.x - if renaming { 2.0 } else { 0.0 };
    (right_edge - screen_label_x).max(0.0)
}

pub(super) fn paint_drag_ghost(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    ghost: &LayerItem,
    cursor_y: f32,
    panel_rect: Rect,
    metrics: LayerPanelMetrics,
) {
    let row = Rect {
        origin: Point2D::new(
            panel_rect.origin.x + 6.0,
            cursor_y - metrics.layer_row_height / 2.0,
        ),
        size: Point2D::new(panel_rect.size.x - 12.0, metrics.layer_row_height - 4.0),
    };
    let bg = Color {
        a: 0.55,
        ..theme.row_selected
    };
    cx.backend.fill_round_rect(row, 6.0, bg);
    let fg = Color {
        a: 0.85,
        ..theme.foreground
    };
    cx.backend.save();
    cx.backend
        .clip_rect(layer_content_clip_rect_with_metrics(row, false, metrics));
    let indent = metrics.row_pad_x + ghost.depth as f32 * 12.0;
    let icon_x = layer_node_icon_x(row, indent, metrics);
    let icon_y = if metrics.touch {
        row.origin.y + (row.size.y - metrics.glyph_size) / 2.0
    } else {
        row.origin.y + 6.0
    };
    draw_icon(
        cx.backend,
        ghost.icon,
        Point2D::new(icon_x, icon_y),
        metrics.glyph_size,
        fg,
        1.4,
    );
    let label_x = icon_x + metrics.glyph_size + if metrics.touch { 8.0 } else { 6.0 };
    let available_w = layer_label_available_width_with_metrics(row, label_x, 0.0, false, metrics);
    let display = truncate_to_fit_measured(cx.backend, &ghost.label, metrics.row_font, available_w);
    let label = TextLayout::single_run(
        &display,
        "system-ui",
        metrics.row_font,
        (fg).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    let baseline = if metrics.touch {
        jian_widgets::centered_text_baseline_y(row, metrics.row_font)
    } else {
        row.origin.y + 17.0
    };
    cx.backend
        .draw_text(&label, Point2D::new(label_x, baseline));
    cx.backend.restore();
}

/// Paint an inline rename input — flat input look (no boxed
/// background) with a subtle primary underline. Text editing,
/// selection, horizontal scroll, and caret blink are owned by
/// `TextInputView`.
#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub(super) fn paint_rename_input(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    input: &TextInputState,
    x: f32,
    row_y: f32,
    available_w: f32,
    now_ms: u64,
) {
    paint_rename_input_with_metrics(
        cx,
        theme,
        input,
        x,
        row_y,
        available_w,
        now_ms,
        LayerPanelMetrics::DESKTOP,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_rename_input_with_metrics(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    input: &TextInputState,
    x: f32,
    row_y: f32,
    available_w: f32,
    now_ms: u64,
    metrics: LayerPanelMetrics,
) {
    if available_w <= 0.0 {
        return;
    }
    let input_w = available_w;
    let input_h = metrics.layer_row_height - if metrics.workbench { 0.0 } else { 4.0 };
    let rect = Rect {
        origin: Point2D::new(x - 2.0, row_y),
        size: Point2D::new(input_w + 4.0, input_h),
    };
    paint_text_input_view_value(
        cx,
        theme,
        input,
        rect,
        metrics.row_font,
        2.0,
        if metrics.touch || metrics.workbench {
            jian_widgets::centered_text_baseline_y(rect, metrics.row_font)
        } else {
            row_y + 17.0
        },
        now_ms,
    );
    // Subtle underline indicates edit mode without the heavy ring.
    let underline = Rect {
        origin: Point2D::new(x - 2.0, row_y + input_h - 1.0),
        size: Point2D::new(input_w + 4.0, 1.0),
    };
    cx.backend.fill_rect(underline, theme.primary);
}

pub(super) fn paint_section_header_with_metrics(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    x: f32,
    y: f32,
    width: f32,
    label: &str,
    metrics: LayerPanelMetrics,
) {
    let header = Rect {
        origin: Point2D::new(x, y),
        size: Point2D::new(width, metrics.section_header_height),
    };
    let header_text = TextLayout::single_run(
        label,
        "system-ui",
        metrics.header_font,
        (theme.muted_foreground).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    let baseline = if metrics.touch {
        jian_widgets::centered_text_baseline_y(header, metrics.header_font)
    } else {
        y + 19.0
    };
    cx.backend
        .draw_text(&header_text, Point2D::new(x + metrics.row_pad_x, baseline));
}

impl LayerPanel {
    pub fn empty() -> Self {
        Self {
            id: WidgetId::new(1000),
            pages: Rc::new(Vec::new()),
            items: Rc::new(Vec::new()),
            theme: Theme::dark(),
            metrics: LayerPanelMetrics::DESKTOP,
            // No editor state (and therefore no locale) is reachable in
            // the empty skeleton — route through the canonical English
            // table instead of hardcoding literals.
            pages_label: op_i18n::translate(op_editor_core::Locale::EnUs, "pages.title"),
            layers_label: op_i18n::translate(op_editor_core::Locale::EnUs, "layers.title"),
            empty_label: op_i18n::translate(op_editor_core::Locale::EnUs, "editorRail.emptyCanvas"),
            empty_help: op_i18n::translate(
                op_editor_core::Locale::EnUs,
                "editorRail.emptyCanvasHelp",
            ),
            drop_target: None,
            drag_ghost: None,
            now_ms: 0,
            rename_input: None,
            selection: SelectionState::empty(),
            hovered_layer: None,
            menu_selection_colors: None,
            focused_eye: None,
            hovered_page: None,
            pages_scroll: LayerScrollSnapshot::default(),
            layers_scroll: LayerScrollSnapshot::default(),
        }
    }
}
