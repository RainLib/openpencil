//! A menu's stable layout projected through the same group transform for
//! painting, row hit tests and accessibility bounds.

use crate::{Color, ImageBlendMode, Point2D, Rect, RenderBackend, Theme};

#[derive(Clone, Copy)]
pub struct MenuFrame {
    pub rect: Rect,
    pub pivot: Point2D,
    pub alpha: f32,
}

impl MenuFrame {
    fn scale(self) -> f32 {
        0.95 + 0.05 * self.alpha
    }

    pub fn project(self, rect: Rect) -> Rect {
        let scale = self.scale();
        Rect {
            origin: self.pivot + (rect.origin - self.pivot) * scale,
            size: rect.size * scale,
        }
    }

    pub fn inverse(self, point: Point2D) -> Point2D {
        self.pivot + (point - self.pivot) * (1.0 / self.scale())
    }

    pub(super) fn paint(
        self,
        backend: &mut dyn RenderBackend,
        draw: impl FnOnce(&mut dyn RenderBackend),
    ) {
        self.paint_with_outset(backend, 2.0, draw);
    }

    pub(super) fn paint_with_outset(
        self,
        backend: &mut dyn RenderBackend,
        outset: f32,
        draw: impl FnOnce(&mut dyn RenderBackend),
    ) {
        if self.alpha <= 0.0 {
            return;
        }
        if self.alpha == 1.0 {
            draw(backend);
            return;
        }
        backend.save();
        backend.scale(Point2D::splat(self.scale()), self.pivot);
        backend.push_composite_layer(
            Rect {
                origin: self.rect.origin - Point2D::splat(outset),
                size: self.rect.size + Point2D::splat(outset * 2.0),
            },
            self.alpha,
            ImageBlendMode::Normal,
        );
        draw(backend);
        backend.restore();
        backend.restore();
    }
}

pub(super) fn palette(mut theme: Theme) -> Theme {
    if theme.background.r < 0.5 {
        theme.popover = Color::rgb_u8(39, 39, 42);
        theme.foreground = Color::rgb_u8(244, 244, 245);
        theme.muted_foreground = Color::rgb_u8(161, 161, 170);
        theme.border = Color::rgb_u8(54, 54, 57);
    }
    theme
}
