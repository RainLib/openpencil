//! TopBar bubble chrome. Property and canvas tooltips retain their skin.

use op_editor_core::ThemeMode;

use crate::widgets::{text_metrics, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout};

const INSET: f32 = 8.0;
const FONT: f32 = 12.0;
pub(super) const PAD: f32 = 12.0;
const SHORTCUT_GAP: f32 = 10.0;
const HEIGHT: f32 = 28.0;
const RADIUS: f32 = 8.0;
const GAP: f32 = 6.0;

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    mode: ThemeMode,
    anchor: Rect,
    viewport_width: f32,
    label: &str,
    shortcut: Option<&str>,
    opacity: f32,
) -> Option<Rect> {
    let available = viewport_width - 2.0 * (INSET + PAD);
    if available <= 0.0 {
        return None;
    }
    let label_width = text_metrics::measure_chrome(cx.backend, label, FONT);
    let hint_width = shortcut.map_or(0.0, |hint| {
        SHORTCUT_GAP + text_metrics::measure_chrome(cx.backend, hint, FONT)
    });
    let (shortcut, hint_width) = if label_width + hint_width <= available {
        (shortcut, hint_width)
    } else {
        (None, 0.0)
    };
    let label = text_metrics::fit_chrome(cx.backend, label, available - hint_width, FONT);
    let text_width = text_metrics::measure_chrome(cx.backend, &label, FONT);
    let width = (text_width + hint_width + PAD * 2.0).min(viewport_width - 2.0 * INSET);
    let pivot = anchor.origin + Point2D::new(anchor.size.x / 2.0, anchor.size.y);
    let left = (pivot.x - width / 2.0).clamp(INSET, (viewport_width - INSET - width).max(INSET));
    let scale = 0.95 + 0.05 * opacity;
    let rect = Rect::xywh(
        pivot.x + (left - pivot.x) * scale,
        pivot.y + GAP * scale,
        width * scale,
        HEIGHT * scale,
    );
    let snow = Color::rgb_u8(250, 250, 250);
    let ink = Color::rgb_u8(24, 24, 27);
    let (fill, text) = match mode {
        ThemeMode::Dark => (snow, ink),
        ThemeMode::Light => (ink, snow),
    };
    let fill = fill.with_alpha(opacity);
    let radius = RADIUS * scale;
    let inset = (radius + 5.0 * scale).min(rect.size.x * 0.5);
    let caret_left = rect.origin.x + inset;
    let caret = pivot.x.clamp(
        caret_left,
        (rect.origin.x + rect.size.x - inset).max(caret_left),
    );
    cx.backend.fill_drop_shadow(
        Rect::xywh(
            rect.origin.x,
            rect.origin.y + 3.0 * scale,
            rect.size.x,
            rect.size.y,
        ),
        radius,
        5.0 * scale,
        Color::BLACK.with_alpha(0.16 * opacity),
    );
    cx.backend.fill_polygon(
        &[
            Point2D::new(caret, rect.origin.y - 5.0 * scale),
            Point2D::new(caret + 5.0 * scale, rect.origin.y),
            Point2D::new(caret - 5.0 * scale, rect.origin.y),
        ],
        fill,
    );
    cx.backend.fill_round_rect(rect, radius, fill);
    let baseline = jian_widgets::centered_text_baseline_y(rect, FONT * scale);
    let mut draw = |text_value: &str, dx, alpha: f32| {
        let run = TextLayout::single_run(
            text_value,
            "system-ui",
            FONT * scale,
            text.with_alpha(alpha * opacity).to_jian(),
            Point2D::ZERO,
        );
        cx.backend
            .draw_text(&run, Point2D::new(rect.origin.x + dx * scale, baseline));
    };
    draw(&label, PAD, 1.0);
    if let Some(hint) = shortcut {
        draw(hint, PAD + text_width + SHORTCUT_GAP, 0.5);
    }
    Some(rect)
}
