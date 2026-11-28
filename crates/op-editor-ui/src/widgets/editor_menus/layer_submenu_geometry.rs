//! Shared Layers child placement, projection, and pointer bridge.

use super::super::editor_menu_popup::MenuFrame;
use crate::{Point2D, Rect};

const WIDTH: f32 = 160.445;
const PAD: f32 = 4.0;
const ROW: f32 = 28.0;
const EDGE: f32 = 8.0;
const OFFSET: f32 = 4.0;
const PIVOT_OUTSET: f32 = 8.0;

#[derive(Clone, Copy)]
pub(super) struct LayerSubmenuGeometry {
    pub frame: MenuFrame,
    pub cross: Rect,
    rows: usize,
    before_last: f32,
}

impl LayerSubmenuGeometry {
    pub fn new(
        root: Rect,
        opener: Rect,
        size: (f32, f32),
        alpha: f32,
        rows: usize,
    ) -> Option<Self> {
        Self::styled(root, opener, size, alpha, rows, WIDTH, 0.0)
    }

    pub fn styled(
        root: Rect,
        opener: Rect,
        size: (f32, f32),
        alpha: f32,
        rows: usize,
        desired_width: f32,
        before_last: f32,
    ) -> Option<Self> {
        let (w, h) = size;
        let height = ROW * rows as f32 + 2.0 * PAD + before_last;
        if h < height || w <= 2.0 * EDGE {
            return None;
        }
        let right = root.origin.x + root.size.x;
        let left_space = root.origin.x - OFFSET - EDGE;
        let right_space = w - EDGE - right - OFFSET;
        let flip = right_space < desired_width && left_space > right_space;
        let width = desired_width.min(if flip { left_space } else { right_space });
        if width <= 2.0 * PAD {
            return None;
        }
        let x = if flip {
            root.origin.x - OFFSET - width
        } else {
            right + OFFSET
        };
        let y = opener.origin.y.clamp(0.0, (h - EDGE - height).max(0.0));
        let rect = Rect::xywh(x, y, width, height);
        let (lo, hi) = if flip {
            (x + width, root.origin.x)
        } else {
            (right, x)
        };
        let top = y.min(opener.origin.y);
        let bottom = (y + height).max(opener.origin.y + opener.size.y);
        Some(Self {
            frame: MenuFrame {
                rect,
                pivot: Point2D::new(
                    if flip {
                        x + width + PIVOT_OUTSET
                    } else {
                        x - PIVOT_OUTSET
                    },
                    y,
                ),
                alpha,
            },
            cross: Rect::xywh(lo, top, (hi - lo).max(0.0), bottom - top),
            rows,
            before_last,
        })
    }

    pub fn row(&self, index: usize) -> Rect {
        let rect = self.frame.rect;
        Rect::xywh(
            rect.origin.x + PAD,
            rect.origin.y
                + PAD
                + ROW * index as f32
                + if index + 1 == self.rows {
                    self.before_last
                } else {
                    0.0
                },
            rect.size.x - 2.0 * PAD,
            ROW,
        )
    }

    pub fn bounds(&self) -> Rect {
        self.frame.project(self.frame.rect)
    }

    pub fn item_at(&self, point: Point2D) -> Option<usize> {
        let point = self.frame.inverse(point);
        (0..self.rows).find(|i| self.row(*i).contains(point))
    }
}
