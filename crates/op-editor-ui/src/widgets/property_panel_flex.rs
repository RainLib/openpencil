//! Flex-layout section paint and geometry helpers.

use crate::theme::Theme;
use crate::util::format_panel_number;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel::{
    LayoutAlignValue, LayoutJustifyValue, NodeSnapshot, PropertyPanelAction,
};
use crate::widgets::property_panel_inputs::{
    paint_input_with_prefix_focused_state, paint_input_with_suffix_focused_state,
    paint_section_divider, paint_section_label, INPUT_HEIGHT, INPUT_RADIUS, PAD_X, SECTION_GAP,
    SECTION_HEADER_HEIGHT,
};
use crate::widgets::property_panel_mode_popover as mode_popover;
use crate::widgets::property_panel_sections::{EditContext, PropertyLabels};
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, TextLayout};
use op_editor_core::{FlexLayout, PaddingEditMode, PropertyFocus};

mod details_layout;
pub(super) use details_layout::FlexDetails;

const DIR_BUTTON_W: f32 = 56.0;
const DIR_BUTTON_H: f32 = 32.0;
const DIR_GAP: f32 = 8.0;
const RADIO_SIZE: f32 = 13.0;
const RADIO_GUTTER: f32 = 6.0 + RADIO_SIZE;

fn padding_mode_popover_layout(details: FlexDetails) -> (Rect, [Rect; 3]) {
    let pop_box = mode_popover::mode_popover_rect_from_gear(
        details.padding_gear(),
        details.width,
        details.touch,
    );
    (
        pop_box,
        mode_popover::mode_popover_rows(pop_box, details.touch),
    )
}

pub fn flex_section_height(
    active: FlexLayout,
    padding_mode: PaddingEditMode,
    touch_controls: bool,
) -> f32 {
    let base = SECTION_HEADER_HEIGHT + DIR_BUTTON_H + 12.0;
    if active == FlexLayout::Free {
        return base + SECTION_GAP;
    }
    FlexDetails::legacy(0.0, SECTION_HEADER_HEIGHT, 0.0, touch_controls)
        .padding_bottom(padding_mode)
        + 12.0
        + SECTION_GAP
}

#[allow(clippy::too_many_arguments)]
pub fn paint_flex_section(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    snapshot: &NodeSnapshot,
    edit: &EditContext<'_>,
    labels: &PropertyLabels,
    locale: op_editor_core::Locale,
    padding_mode: PaddingEditMode,
    touch_controls: bool,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let direction_y = paint_section_label(cx, theme, labels.flex_layout, x, y, width);
    paint_direction_buttons(cx, theme, snapshot.flex_layout, x, direction_y);
    let y = if snapshot.flex_layout == FlexLayout::Free {
        direction_y + DIR_BUTTON_H + 12.0
    } else {
        let details = FlexDetails::legacy(x, direction_y, width, touch_controls);
        details.paint(cx, theme, snapshot, edit, locale, padding_mode);
        details.padding_bottom(padding_mode) + 12.0
    };
    paint_section_divider(cx, theme, x, y, width);
    y + SECTION_GAP
}

#[allow(clippy::too_many_arguments)]
pub fn push_flex_input_rects(
    rects: &mut Vec<(PropertyFocus, Rect)>,
    x0: f32,
    y: f32,
    width: f32,
    active: FlexLayout,
    justify: LayoutJustifyValue,
    padding_mode: PaddingEditMode,
    touch_controls: bool,
) {
    if active == FlexLayout::Free {
        return;
    }
    FlexDetails::legacy(x0, y + SECTION_HEADER_HEIGHT, width, touch_controls).push_inputs(
        rects,
        justify,
        padding_mode,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn push_flex_action_rects(
    out: &mut Vec<(PropertyPanelAction, Rect)>,
    x0: f32,
    y: f32,
    width: f32,
    active: FlexLayout,
    justify: LayoutJustifyValue,
    padding_mode_popover_open: bool,
    touch_controls: bool,
) {
    let row_x = x0 + PAD_X;
    let modes = [
        FlexLayout::Free,
        FlexLayout::Vertical,
        FlexLayout::Horizontal,
    ];
    // Continuous even cells over the same footprint the ToggleGroup paints.
    let cell_w = (DIR_BUTTON_W * 3.0 + DIR_GAP * 2.0) / 3.0;
    for (i, mode) in modes.iter().enumerate() {
        out.push((
            PropertyPanelAction::SetFlexLayout(*mode),
            Rect {
                origin: Point2D::new(row_x + i as f32 * cell_w, y),
                size: Point2D::new(cell_w, DIR_BUTTON_H),
            },
        ));
    }
    if active == FlexLayout::Free {
        return;
    }
    FlexDetails::legacy(x0, y, width, touch_controls).push_actions(
        out,
        active,
        justify,
        padding_mode_popover_open,
    );
}

impl FlexDetails {
    pub(super) fn push_inputs(
        self,
        rects: &mut Vec<(PropertyFocus, Rect)>,
        justify: LayoutJustifyValue,
        padding_mode: PaddingEditMode,
    ) {
        if !is_distributed(justify) {
            rects.push((PropertyFocus::LayoutGap, self.gap_input()));
        }
        rects.extend(
            self.padding_fields(padding_mode)
                .map(|(field, _, rect)| (field, rect)),
        );
    }

    pub(super) fn push_actions(
        self,
        out: &mut Vec<(PropertyPanelAction, Rect)>,
        active: FlexLayout,
        justify: LayoutJustifyValue,
        padding_open: bool,
    ) {
        for row in 0..3 {
            for col in 0..3 {
                let (justify_value, align) = alignment_cell_values(active, col, row);
                let action = if is_distributed(justify) {
                    PropertyPanelAction::SetLayoutAlign(align)
                } else {
                    PropertyPanelAction::SetLayoutAlignment {
                        justify: justify_value,
                        align,
                    }
                };
                out.push((action, self.grid_cell(col, row)));
            }
        }

        let mut start = self.gap_row(0);
        if self.touch {
            start.origin.x += RADIO_GUTTER - start.size.y;
            start.size.x = start.size.y;
        } else {
            start.origin.x -= (RADIO_GUTTER - RADIO_SIZE) / 2.0;
            start.size.x = RADIO_GUTTER;
        }
        out.extend([
            (
                PropertyPanelAction::SetLayoutJustify(LayoutJustifyValue::Start),
                start,
            ),
            (
                PropertyPanelAction::SetLayoutJustify(LayoutJustifyValue::SpaceBetween),
                self.gap_row(1),
            ),
            (
                PropertyPanelAction::SetLayoutJustify(LayoutJustifyValue::SpaceAround),
                self.gap_row(2),
            ),
            (
                PropertyPanelAction::TogglePaddingModePopover,
                self.padding_gear(),
            ),
        ]);
        if padding_open {
            let (_, rows) = padding_mode_popover_layout(self);
            out.extend(
                PaddingEditMode::ALL
                    .into_iter()
                    .zip(rows)
                    .map(|(mode, rect)| (PropertyPanelAction::SetPaddingMode(mode), rect)),
            );
        }
    }

    pub(super) fn paint(
        self,
        cx: &mut PaintCx<'_>,
        theme: &Theme,
        snapshot: &NodeSnapshot,
        edit: &EditContext<'_>,
        locale: op_editor_core::Locale,
        padding_mode: PaddingEditMode,
    ) {
        paint_alignment_and_gap(cx, theme, snapshot, edit, locale, self);
        paint_padding_inputs(cx, theme, snapshot, edit, locale, padding_mode, self);
    }

    pub(super) fn paint_popup(
        self,
        cx: &mut PaintCx<'_>,
        theme: &Theme,
        locale: op_editor_core::Locale,
        active_mode: PaddingEditMode,
        hover: Option<usize>,
    ) {
        let (pop_box, rows) = padding_mode_popover_layout(self);
        mode_popover::paint_mode_popover(
            cx,
            theme,
            locale,
            "padding.paddingValues",
            active_mode,
            hover,
            pop_box,
            &rows,
            RADIO_SIZE,
            RADIO_GUTTER,
        );
    }
}

fn is_distributed(justify: LayoutJustifyValue) -> bool {
    matches!(
        justify,
        LayoutJustifyValue::SpaceBetween | LayoutJustifyValue::SpaceAround
    )
}

fn alignment_cell_values(
    active: FlexLayout,
    col: usize,
    row: usize,
) -> (LayoutJustifyValue, LayoutAlignValue) {
    let (main, cross) = if active == FlexLayout::Vertical {
        (row, col)
    } else {
        (col, row)
    };
    (position_to_justify(main), position_to_align(cross))
}

fn paint_direction_buttons(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    active: FlexLayout,
    x: f32,
    y: f32,
) {
    let modes = [
        (FlexLayout::Free, Icon::LayoutGrid),
        (FlexLayout::Vertical, Icon::Rows3),
        (FlexLayout::Horizontal, Icon::Columns3),
    ];
    // Fixed-width icon segmented control via jian ToggleGroup; font_size 14
    // yields an 18px icon (font + 4), matching the previous cells. The outer
    // rect spans the same footprint (3 buttons + 2 gaps) the hit walker covers.
    let labels: Vec<&str> = modes.iter().map(|_| "").collect();
    let icon_paths: Vec<&[&str]> = modes.iter().map(|(_, icon)| icon.paths()).collect();
    let active_idx = modes.iter().position(|(m, _)| *m == active).unwrap_or(0);
    let total_w = DIR_BUTTON_W * 3.0 + DIR_GAP * 2.0;
    jian_widgets::components::toggle_group::ToggleGroup {
        options: &labels,
        icons: Some(&icon_paths),
        active: active_idx,
        hover: None,
        font_size: 14.0,
    }
    .paint(
        cx.backend,
        Rect {
            origin: Point2D::new(x + PAD_X, y),
            size: Point2D::new(total_w, DIR_BUTTON_H),
        },
        &crate::widgets::button::tokens_from_theme(theme),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_alignment_and_gap(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    snapshot: &NodeSnapshot,
    edit: &EditContext<'_>,
    locale: op_editor_core::Locale,
    details: FlexDetails,
) {
    paint_sub_label(
        cx,
        theme,
        op_i18n::translate(locale, "layout.alignment"),
        details.x + PAD_X,
        details.y,
    );
    paint_alignment_grid(cx, theme, snapshot, details);
    let start = details.gap_row(0);
    let gap_rect = details.gap_input();
    paint_radio_circle(
        cx,
        theme,
        start.origin.x,
        start.origin.y + (start.size.y - RADIO_SIZE) / 2.0,
        snapshot.layout_justify == LayoutJustifyValue::Start,
    );
    let gap_text = format_panel_number(snapshot.layout_gap);
    // Distribution keeps the stored numeric gap but overrides it visually and disallows focus.
    if is_distributed(snapshot.layout_justify) {
        cx.backend
            .fill_round_rect(gap_rect, INPUT_RADIUS, theme.muted);
        let muted = TextLayout::single_run(
            &gap_text,
            "system-ui",
            12.0,
            (theme.muted_foreground).to_jian(),
            Point2D::new(0.0, 0.0),
        );
        cx.backend.draw_text(
            &muted,
            Point2D::new(
                gap_rect.origin.x + 10.0,
                gap_rect.origin.y + gap_rect.size.y / 2.0 + 4.0,
            ),
        );
    } else {
        paint_input_with_suffix_focused_state(
            cx,
            theme,
            gap_rect,
            edit.value_for(PropertyFocus::LayoutGap, &gap_text),
            "",
            edit.focus == Some(PropertyFocus::LayoutGap),
            edit.caret_at(PropertyFocus::LayoutGap),
            edit.select_all_at(PropertyFocus::LayoutGap),
            edit.input_at(PropertyFocus::LayoutGap),
            edit.now_ms,
        );
    }

    for (i, mode, key) in [
        (1, LayoutJustifyValue::SpaceBetween, "layout.spaceBetween"),
        (2, LayoutJustifyValue::SpaceAround, "layout.spaceAround"),
    ] {
        let row = details.gap_row(i);
        paint_radio_circle(
            cx,
            theme,
            row.origin.x,
            row.origin.y + (row.size.y - RADIO_SIZE) / 2.0,
            snapshot.layout_justify == mode,
        );
        let mut title = std::borrow::Cow::Borrowed(op_i18n::translate(locale, key));
        if details.compact {
            title = std::borrow::Cow::Owned(crate::widgets::text_metrics::fit_chrome(
                cx.backend,
                &title,
                (row.size.x - RADIO_GUTTER).max(0.0),
                10.0,
            ));
        }
        paint_gap_row_label(
            cx,
            theme,
            row.origin.x + RADIO_GUTTER,
            row.origin.y,
            row.size.y,
            &title,
        );
    }
}

fn paint_padding_inputs(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    snapshot: &NodeSnapshot,
    edit: &EditContext<'_>,
    locale: op_editor_core::Locale,
    padding_mode: PaddingEditMode,
    details: FlexDetails,
) {
    paint_sub_label(
        cx,
        theme,
        op_i18n::translate(locale, "padding.title"),
        details.x + PAD_X,
        details.padding_label_y(),
    );
    // Preserve the gear art and popup anchor, including the legacy touch target.
    draw_icon(
        cx.backend,
        Icon::Settings,
        Point2D::new(
            details.x + details.width - PAD_X - 16.0,
            details.padding_label_y(),
        ),
        14.0,
        theme.muted_foreground,
        1.5,
    );
    let p = &snapshot.layout_padding;
    for (focus, prefix, rect) in details.padding_fields(padding_mode) {
        let value = format_panel_number(match focus {
            PropertyFocus::PaddingTop => p.top,
            PropertyFocus::PaddingRight => p.right,
            PropertyFocus::PaddingBottom => p.bottom,
            PropertyFocus::PaddingLeft => p.left,
            _ => unreachable!("padding fields only"),
        });
        paint_input_with_prefix_focused_state(
            cx,
            theme,
            rect,
            prefix,
            edit.value_for(focus, &value),
            edit.focus == Some(focus),
            edit.caret_at(focus),
            edit.select_all_at(focus),
            edit.input_at(focus),
            edit.now_ms,
        );
    }
}

/// Paint the legacy padding-mode popup at its established section anchor.
#[allow(clippy::too_many_arguments)]
pub fn paint_padding_mode_popover(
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
    FlexDetails::legacy(x0, y, width, touch_controls).paint_popup(
        cx,
        theme,
        locale,
        active_mode,
        hover,
    );
}

fn paint_alignment_grid(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    snapshot: &NodeSnapshot,
    details: FlexDetails,
) {
    let is_space = is_distributed(snapshot.layout_justify);
    cx.backend.fill_round_rect(details.grid(), 6.0, theme.muted);
    for row in 0..3 {
        for col in 0..3 {
            let (justify, align) = alignment_cell_values(snapshot.flex_layout, col, row);
            let active = if is_space {
                snapshot.layout_align == align
            } else {
                snapshot.layout_justify == justify && snapshot.layout_align == align
            };
            let cell = details.grid_cell(col, row);
            let size = if active { 10.0 } else { 4.0 };
            let origin = cell.origin + (cell.size - Point2D::splat(size)) * 0.5;
            let dot = Rect::xywh(origin.x, origin.y, size, size);
            cx.backend.fill_round_rect(
                dot,
                if active { 2.0 } else { 4.0 },
                if active {
                    theme.primary
                } else {
                    theme.muted_foreground
                },
            );
        }
    }
}

/// Compact radio circle at this section's `RADIO_SIZE` — the shared
/// jian `Radio` paint lives in `property_panel_mode_popover`.
fn paint_radio_circle(cx: &mut PaintCx<'_>, theme: &Theme, x: f32, y: f32, selected: bool) {
    mode_popover::paint_radio_circle(cx, theme, x, y, RADIO_SIZE, selected);
}

/// 10px muted label vertically centred in its radio row.
fn paint_gap_row_label(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    x: f32,
    row_y: f32,
    row_h: f32,
    title: &str,
) {
    let label = TextLayout::single_run(
        title,
        "system-ui",
        10.0,
        (theme.muted_foreground).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend
        .draw_text(&label, Point2D::new(x, row_y + row_h / 2.0 + 4.0));
}

fn paint_sub_label(cx: &mut PaintCx<'_>, theme: &Theme, label: &str, x: f32, y: f32) {
    let layout = TextLayout::single_run(
        label,
        "system-ui",
        10.0,
        (theme.muted_foreground).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(&layout, Point2D::new(x, y + 13.0));
}

fn position_to_justify(index: usize) -> LayoutJustifyValue {
    match index {
        0 => LayoutJustifyValue::Start,
        1 => LayoutJustifyValue::Center,
        _ => LayoutJustifyValue::End,
    }
}

fn position_to_align(index: usize) -> LayoutAlignValue {
    match index {
        0 => LayoutAlignValue::Start,
        1 => LayoutAlignValue::Center,
        _ => LayoutAlignValue::End,
    }
}
