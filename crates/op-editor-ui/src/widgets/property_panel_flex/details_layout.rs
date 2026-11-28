//! Shared rectangles for flex details, independent of the direction selector.

use super::{DIR_BUTTON_H, INPUT_HEIGHT, PAD_X, RADIO_GUTTER};
use crate::Rect;
use op_editor_core::{PaddingEditMode, PropertyFocus};

#[derive(Clone, Copy)]
pub(crate) struct FlexDetails {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) touch: bool,
    pub(super) compact: bool,
}

impl FlexDetails {
    const LABEL: f32 = 18.0;
    const PADDING_GAP: f32 = 6.0;

    pub(super) fn legacy(x: f32, direction_y: f32, width: f32, touch: bool) -> Self {
        Self {
            x,
            y: direction_y + DIR_BUTTON_H + 12.0 + 10.0,
            width,
            touch,
            compact: false,
        }
    }

    pub(crate) fn frame(x: f32, y: f32, width: f32) -> Self {
        Self {
            x,
            y,
            width,
            touch: false,
            compact: true,
        }
    }

    // Cell width/height, edge inset and interior gaps. A gap is deliberately
    // not a hit target, including when one of its adjacent cells is selected.
    fn grid_metrics(self) -> (f32, f32, f32, f32, f32) {
        if self.compact {
            (26.0, 20.0, 2.0, 6.0, 4.0)
        } else {
            (34.0, if self.touch { 30.0 } else { 22.0 }, 8.0, 3.0, 3.0)
        }
    }

    pub(super) fn grid(self) -> Rect {
        let (w, h, pad, gx, gy) = self.grid_metrics();
        Rect::xywh(
            self.x + PAD_X,
            self.y + Self::LABEL,
            3.0 * w + 2.0 * (pad + gx),
            3.0 * h + 2.0 * (pad + gy),
        )
    }

    pub(crate) fn grid_cell(self, col: usize, row: usize) -> Rect {
        let (w, h, pad, gx, gy) = self.grid_metrics();
        let grid = self.grid();
        Rect::xywh(
            grid.origin.x + pad + col as f32 * (w + gx),
            grid.origin.y + pad + row as f32 * (h + gy),
            w,
            h,
        )
    }

    pub(super) fn gap_row(self, i: usize) -> Rect {
        let grid = self.grid();
        let x = grid.origin.x + grid.size.x + if self.compact { 6.0 } else { 8.0 };
        let h = if self.touch {
            30.0
        } else if self.compact {
            22.0
        } else {
            20.0
        };
        Rect::xywh(
            x,
            grid.origin.y + i as f32 * (h + 2.0),
            self.x + self.width - PAD_X - x,
            h,
        )
    }

    pub(super) fn gap_input(self) -> Rect {
        let r = self.gap_row(0);
        Rect::xywh(
            r.origin.x + RADIO_GUTTER,
            r.origin.y,
            r.size.x - RADIO_GUTTER,
            r.size.y,
        )
    }

    pub(super) fn padding_label_y(self) -> f32 {
        let grid = self.grid();
        let last = self.gap_row(2);
        (grid.origin.y + grid.size.y).max(last.origin.y + last.size.y)
            + if self.compact { 4.0 } else { 8.0 }
    }

    pub(super) fn padding_gear(self) -> Rect {
        let size = if self.touch { 30.0 } else { 18.0 };
        Rect::xywh(
            self.x + self.width - PAD_X - size,
            self.padding_label_y() + 7.0 - size / 2.0,
            size,
            size,
        )
    }

    pub(super) fn padding_input(self, col: usize, row: usize, single: bool) -> Rect {
        let full = self.width - PAD_X * 2.0;
        let gap = if self.compact { 6.0 } else { 8.0 };
        let w = if single { full } else { (full - gap) / 2.0 };
        let h = if self.compact { 24.0 } else { INPUT_HEIGHT };
        Rect::xywh(
            self.x + PAD_X + col as f32 * (w + gap),
            self.padding_label_y() + Self::LABEL + row as f32 * (h + Self::PADDING_GAP),
            w,
            h,
        )
    }

    pub(crate) fn padding_bottom(self, mode: PaddingEditMode) -> f32 {
        let r = self.padding_input(
            0,
            if mode == PaddingEditMode::Individual {
                1
            } else {
                0
            },
            false,
        );
        r.origin.y + r.size.y
    }

    pub(super) fn padding_fields(
        self,
        mode: PaddingEditMode,
    ) -> impl Iterator<Item = (PropertyFocus, &'static str, Rect)> {
        use PropertyFocus::{PaddingBottom, PaddingLeft, PaddingRight, PaddingTop};
        let fields = match mode {
            PaddingEditMode::Single => [Some((PaddingTop, "")), None, None, None],
            PaddingEditMode::Axis => [
                Some((PaddingRight, "H")),
                Some((PaddingTop, "V")),
                None,
                None,
            ],
            PaddingEditMode::Individual => [
                Some((PaddingTop, "T")),
                Some((PaddingRight, "R")),
                Some((PaddingBottom, "B")),
                Some((PaddingLeft, "L")),
            ],
        };
        fields
            .into_iter()
            .enumerate()
            .filter_map(move |(i, field)| {
                let (field, prefix) = field?;
                Some((
                    field,
                    prefix,
                    self.padding_input(i % 2, i / 2, mode == PaddingEditMode::Single),
                ))
            })
    }
}
