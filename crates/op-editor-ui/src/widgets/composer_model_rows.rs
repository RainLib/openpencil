//! The scrollable model catalog in the professional composer popup.
//! Keep the dense rows distinct from the wider Studio picker.

use jian_widgets::components::select::SelectState;
use op_editor_core::chat::ModelEntry;

use super::super::{composer::reasoning, Row};
use super::{theme_is_dark, PickerTokens};
use crate::widgets::{
    icons::{draw_icon, Icon},
    text_metrics, PaintCx,
};
use crate::{Color, Point2D, Rect, TextLayout, Theme};

const LEFT: f32 = 12.0;
const TRACK: f32 = 14.0;
const TEXT: f32 = 11.5;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    tokens: &PickerTokens,
    band: Rect,
    row: &Row,
    models: &[ModelEntry],
    selected: usize,
    state: &SelectState,
) {
    if let Row::Header { first_group, label } = row {
        if !first_group {
            cx.backend.fill_rect(
                Rect::xywh(
                    band.origin.x + 1.0,
                    band.origin.y,
                    (band.size.x - 12.0).max(0.0),
                    1.0,
                ),
                tokens.hairline,
            );
        }
        draw_label(
            cx,
            band,
            label,
            11.0,
            600,
            tokens.ink.with_alpha(0.46),
            TRACK,
        );
        return;
    }
    let Row::Model { idx, .. } = row else {
        return;
    };
    let entry = &models[*idx];
    let selected = *idx == selected;
    let highlighted = selected || state.hover == Some(*idx) || state.pressed == Some(*idx);
    if highlighted {
        cx.backend.fill_round_rect(
            Rect::xywh(
                band.origin.x + 5.0,
                band.origin.y,
                (band.size.x - 5.0 - TRACK).max(0.0),
                band.size.y,
            ),
            7.0,
            tokens.hover_fill,
        );
    }
    let ink = if theme_is_dark(theme) {
        Color::rgb_u8(244, 244, 245)
    } else {
        tokens.ink
    };
    let effort = reasoning::available(entry);
    let right = if effort { 39.0 } else { TRACK + 7.0 };
    draw_label(
        cx,
        band,
        &entry.display_name,
        TEXT,
        400,
        ink,
        right + if selected { 17.0 } else { 0.0 },
    );
    if selected {
        let pos = Point2D::new(
            band.origin.x + band.size.x - right - 12.0,
            band.origin.y + (band.size.y - 11.0) * 0.5,
        );
        draw_icon(cx.backend, Icon::Check, pos, 11.0, tokens.muted, 1.5);
    }
    if effort && highlighted {
        let hit = reasoning::button(band);
        draw_icon(
            cx.backend,
            Icon::ChevronRight,
            hit.origin + (hit.size - Point2D::splat(10.0)) * 0.5,
            10.0,
            tokens.muted,
            1.4,
        );
    }
}

fn draw_label(
    cx: &mut PaintCx<'_>,
    band: Rect,
    value: &str,
    size: f32,
    weight: u16,
    ink: Color,
    right: f32,
) {
    let text = crate::util::ellipsize_to_width(value, (band.size.x - LEFT - right).max(0.0), |s| {
        text_metrics::measure_chrome_weighted(cx.backend, s, size, weight)
    });
    let layout = TextLayout::single_run(&text, "system-ui", size, ink.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    cx.backend.draw_text(
        &layout,
        Point2D::new(
            band.origin.x + LEFT,
            jian_widgets::centered_text_baseline_y(band, size),
        ),
    );
}
