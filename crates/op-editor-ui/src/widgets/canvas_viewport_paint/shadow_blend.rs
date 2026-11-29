//! Composite the isolated shadow pixels, never the node's entire paint.

use super::PaintCx;
use crate::util::rect_has_finite_area;
use crate::{ImageBlendMode, Rect};

pub(super) fn paint_mode(mode: ImageBlendMode) -> ImageBlendMode {
    // Pen's shadow Linear Burn renders as Multiply. Keep its distinct wire
    // value so the Inspector and imported documents preserve the choice.
    match mode {
        ImageBlendMode::LinearBurn => ImageBlendMode::Multiply,
        mode => mode,
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    bounds: Rect,
    mode: ImageBlendMode,
    draw: impl FnOnce(&mut PaintCx<'_>),
) {
    let mode = paint_mode(mode);
    if mode == ImageBlendMode::Normal {
        draw(cx);
    } else if rect_has_finite_area(bounds) {
        cx.backend.push_composite_layer(bounds, 1.0, mode);
        draw(cx);
        cx.backend.restore();
    }
}
