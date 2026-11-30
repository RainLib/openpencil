//! The operable Move union, separate from Scale's geometry and chip styling.

use super::canvas_text_edit::{measure_line_width, text_edit_layout_with_line_box};
use super::canvas_viewport::CanvasPaintDetails;
use super::canvas_viewport_overlay::{paint_selection_overlay, SCALE_ACCENT as ACCENT};
use super::selection_move::project;
use super::{text_metrics, PaintCx};
use crate::layout_scene::{NodeKind, SceneNode, SceneTextAlign};
use crate::theme::Theme;
use crate::{Color, Point2D, Rect, TextBaselineRequest, TextLayout};
use op_editor_core::{DocRect, Viewport};

pub(super) struct MoveOverlay<'a> {
    pub(super) viewport: &'a Viewport,
    pub(super) canvas: Rect,
    pub(super) theme: &'a Theme,
    pub(super) details: CanvasPaintDetails<'a>,
}

impl MoveOverlay<'_> {
    pub(super) fn paint(
        &self,
        cx: &mut PaintCx<'_>,
        bounds: DocRect,
        roots: &[SceneNode],
        selection: &[String],
    ) {
        for root in roots.iter().filter(|root| selection.contains(&root.id)) {
            let b = root.aggregate_bounds();
            let rect = project(
                DocRect {
                    x: b.origin.x.into(),
                    y: b.origin.y.into(),
                    w: b.size.x.into(),
                    h: b.size.y.into(),
                },
                self.canvas,
                self.viewport,
            );
            if matches!(root.kind, NodeKind::Text) {
                self.paint_text_baselines(cx, root, rect);
            } else {
                paint_selection_overlay(cx, rect, self.theme, false, false, true, None);
            }
        }
        let union = project(bounds, self.canvas, self.viewport);
        paint_selection_overlay(cx, union, self.theme, false, true, true, None);
        paint_chip(cx, self.canvas, union, bounds);
    }

    fn paint_text_baselines(&self, cx: &mut PaintCx<'_>, node: &SceneNode, rect: Rect) {
        let line_box = self
            .details
            .auto_line_boxes
            .and_then(|boxes| boxes.get(&node.id).cloned());
        let text = text_edit_layout_with_line_box(cx.backend, node, line_box);
        let first = text.auto_baseline.unwrap_or_else(|| {
            if node.line_height > 0.0 {
                cx.backend.text_first_baseline(&TextBaselineRequest {
                    text: text.lines.first().map_or("", String::as_str),
                    font_family: &text.family,
                    font_size: text.font_size,
                    font_weight: text.weight,
                    italic: text.italic,
                    line_height: node.line_height,
                })
            } else {
                cx.backend
                    .text_ascent_family(text.font_size, &text.family, text.weight)
            }
        });
        let zoom = self.viewport.zoom;
        for (index, line) in text.lines.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            let y = (first + index as f32 * text.line_h) * zoom;
            if y > rect.size.y {
                break;
            }
            let width = measure_line_width(
                cx.backend,
                line,
                text.font_size,
                text.weight,
                text.letter_spacing,
                (&text.family, text.italic),
            );
            let slack = (text.align_width - width).max(0.0);
            let offset = match text.text_align {
                SceneTextAlign::Center => slack * 0.5,
                SceneTextAlign::Right => slack,
                SceneTextAlign::Left | SceneTextAlign::Justify => 0.0,
            };
            let end = ((offset + width) * zoom).min(rect.size.x);
            if end > offset * zoom {
                cx.backend.stroke_line(
                    rect.origin + Point2D::new(offset * zoom, y),
                    rect.origin + Point2D::new(end, y),
                    ACCENT,
                    1.0,
                );
            }
        }
    }
}

fn dimension(value: f64) -> String {
    let number = format!("{value:.2}");
    number
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn paint_chip(cx: &mut PaintCx<'_>, canvas: Rect, union: Rect, bounds: DocRect) {
    const HEIGHT: f32 = 19.0;
    const GAP: f32 = 6.0;
    const PAD: f32 = 4.0;
    const MARGIN: f32 = 4.0;
    const FONT_SIZE: f32 = 12.0;
    const WEIGHT: u16 = 500;
    let label = format!("{} × {}", dimension(bounds.w), dimension(bounds.h));
    let width =
        text_metrics::measure_chrome_weighted(cx.backend, &label, FONT_SIZE, WEIGHT) + PAD * 2.0;
    if width + 2.0 * MARGIN > canvas.size.x || HEIGHT + 2.0 * MARGIN > canvas.size.y {
        return;
    }
    let x = (union.origin.x + (union.size.x - width) * 0.5).clamp(
        canvas.origin.x + MARGIN,
        canvas.origin.x + canvas.size.x - width - MARGIN,
    );
    let y = (union.origin.y + union.size.y + GAP).clamp(
        canvas.origin.y + MARGIN,
        canvas.origin.y + canvas.size.y - HEIGHT - MARGIN,
    );
    cx.backend
        .fill_round_rect(Rect::xywh(x, y, width, HEIGHT), 4.0, ACCENT);
    let text = TextLayout::single_run(
        &label,
        "system-ui",
        FONT_SIZE,
        Color::WHITE.to_jian(),
        Point2D::ZERO,
    )
    .with_font_weight(WEIGHT);
    cx.backend.draw_text(&text, Point2D::new(x + PAD, y + 14.0));
}
