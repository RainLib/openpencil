use super::{PreparedRun, RunKey};
use crate::backend::frame_generated_fill::FillTarget;
use crate::NativeBackend;
use op_editor_core::text_script::needs_complex_shaping;
use op_editor_ui::tracked_text::{TrackedText, TrackedTextPainter};
use skia_safe::{Canvas, Paint, PaintStyle, Point};

impl TrackedTextPainter for FillTarget {
    fn draw_tracked_text(&self, text: &TrackedText<'_>) -> Option<(f32, f32)> {
        let mut surface = self.surface.try_borrow_mut().ok()?;
        self.resources
            .backend
            .try_borrow_mut()
            .ok()?
            .paint_tracked_text(surface.canvas(), text)
    }
}

impl NativeBackend {
    pub(in crate::backend) fn paint_tracked_text(
        &mut self,
        canvas: &Canvas,
        text: &TrackedText<'_>,
    ) -> Option<(f32, f32)> {
        if text.text.len() < 2 || needs_complex_shaping(text.text) {
            return None;
        }
        let key = RunKey::new(text.text, text.family, text.size, text.weight, text.italic);
        jian_skia::with_font_lock(|| {
            self.text_runs.with_run(key, &self.font_resolver, |run| {
                run.draw_tracked(canvas, text)
            })
        })
    }
}

impl PreparedRun {
    fn draw_tracked(&self, canvas: &Canvas, text: &TrackedText<'_>) -> Option<(f32, f32)> {
        // Missing/scalar-to-multiple glyphs require the original scalar
        // fallback. Verify every segment before the first destination write.
        let mut bytes = 0;
        for part in &self.segments {
            let glyphs = part.glyphs();
            if glyphs.ids.len() != part.text.chars().count() || glyphs.ids.contains(&0) {
                return None;
            }
            bytes += part.text.len();
        }
        if bytes != text.text.len() {
            return None;
        }
        let ink = text.ink.to_jian();
        let mut paint = Paint::new(
            skia_safe::Color4f::from(skia_safe::Color::from_argb(
                ink.a(),
                ink.r(),
                ink.g(),
                ink.b(),
            )),
            None,
        );
        paint.set_anti_alias(true);
        let mut cursor = text.origin.x;
        let mut end = cursor;
        for part in &self.segments {
            let glyphs = part.glyphs();
            let mut positions = Vec::with_capacity(glyphs.ids.len());
            for (ch, width) in part.text.chars().zip(&glyphs.widths) {
                positions.push(Point::new(cursor, text.origin.y));
                end = cursor + width;
                cursor = end + text.tracking;
                if ch == ' ' {
                    cursor += text.justify;
                }
            }
            if part.synthetic_bold && text.weight >= 600 {
                paint.set_style(PaintStyle::StrokeAndFill);
                paint.set_stroke_width(text.size * 0.06);
            } else {
                paint.set_style(PaintStyle::Fill);
                paint.set_stroke_width(0.0);
            }
            canvas.draw_glyphs_at(
                &glyphs.ids,
                positions.as_slice(),
                (0.0, 0.0),
                &part.font,
                &paint,
            );
        }
        Some((cursor, end))
    }
}
