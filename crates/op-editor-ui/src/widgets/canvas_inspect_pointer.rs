use super::{
    paint_rim, paint_soft_shadow, text_metrics, Color, PaintCx, Point2D, Rect, TextLayout,
};

/// Inspection and external MCP presence use a screen-sized arrow and nameplate.
pub(crate) fn paint_external_cursor(
    cx: &mut PaintCx<'_>,
    pos: Point2D,
    color: Color,
    name: &str,
    alpha: f32,
) {
    if alpha <= 0.0 {
        return;
    }
    let at = |x, y| Point2D::new(pos.x + x, pos.y + y);
    let arrow = [at(0.0, 0.0), at(17.0, 6.2), at(8.8, 8.7), at(6.0, 17.0)];
    paint_soft_shadow(cx, &arrow, alpha);
    paint_rim(cx, &arrow, alpha);
    cx.backend.fill_polygon(&arrow, color.with_alpha(alpha));
    if name.is_empty() {
        return;
    }
    const FONT: f32 = 11.0;
    const PAD: f32 = 5.0;
    let tag = Rect::xywh(
        pos.x + 14.5,
        pos.y + 14.5,
        text_metrics::measure_chrome(cx.backend, name, FONT) + 2.0 * PAD,
        17.0,
    );
    cx.backend.fill_drop_shadow(
        Rect::xywh(tag.origin.x, tag.origin.y + 1.0, tag.size.x, tag.size.y),
        3.0,
        2.0,
        Color::BLACK.with_alpha(0.28 * alpha),
    );
    cx.backend
        .fill_round_rect(tag, 3.0, color.with_alpha(alpha));
    let ink = if 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b > 0.47 {
        15
    } else {
        255
    };
    let label = TextLayout::single_run(
        name,
        "system-ui",
        FONT,
        jian_core::scene::Color::rgba(ink, ink, ink, (alpha * 255.0) as u8),
        Point2D::ZERO,
    );
    cx.backend.draw_text(
        &label,
        Point2D::new(tag.origin.x + PAD, tag.origin.y + 12.4),
    );
}
