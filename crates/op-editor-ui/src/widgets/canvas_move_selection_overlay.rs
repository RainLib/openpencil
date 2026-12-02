//! The operable Move union and its constituent text and node outlines.

use super::canvas_selection_overlay::paint_selection_label;
use super::canvas_text_edit::{measure_line_width, text_edit_layout_with_line_box};
use super::canvas_viewport::{
    builders::format_dimension_label, selection_grips_visible, CanvasPaintDetails,
};
use super::canvas_viewport_overlay::{paint_selection_overlay, SELECTION_ACCENT as ACCENT};
use super::selection_move::project;
use super::PaintCx;
use crate::layout_scene::{NodeKind, SceneNode, SceneTextAlign};
use crate::{Point2D, Rect, TextBaselineRequest};
use op_editor_core::{DocRect, Viewport};

pub(super) struct MoveOverlay<'a> {
    pub(super) viewport: &'a Viewport,
    pub(super) canvas: Rect,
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
                paint_selection_overlay(cx, rect, ACCENT, false);
            }
        }
        let union = project(bounds, self.canvas, self.viewport);
        paint_selection_overlay(cx, union, ACCENT, true);
        if selection_grips_visible(union) {
            let label = format_dimension_label(bounds.w as f32, bounds.h as f32, false);
            paint_selection_label(cx, self.canvas, union, &label, ACCENT);
        }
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
