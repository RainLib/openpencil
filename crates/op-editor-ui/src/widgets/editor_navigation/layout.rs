use super::{
    rows::{rows, Group, Row},
    View,
};
use crate::{widgets::host_canvas_geometry as geometry, Point2D, Rect};
use op_editor_core::EditorState;

pub(super) const EDGE: f32 = 8.0;
const PALETTE_EDGE: f32 = 16.0;
const COMMAND_ROW: f32 = 36.0;
const FIND_ROW: f32 = 32.0;
const ZOOM_ROW: f32 = 32.0;
const ZOOM_PAD: f32 = 6.0;

#[derive(Clone, Copy)]
pub(super) struct Motion {
    pub opacity: f32,
    pub scale: f32,
    pub y_shift: f32,
}

impl Motion {
    pub fn for_view(state: &EditorState, view: View, now: u64) -> Option<Self> {
        if view == View::Zoom {
            let ui = &state.editor_ui;
            let s = ui
                .editor_navigation
                .zoom_menu
                .sample(now, ui.reduced_motion)?;
            return Some(Self {
                opacity: s.opacity,
                scale: s.scale,
                y_shift: s.y_shift,
            });
        }
        let opacity = if view == View::Commands {
            state
                .editor_ui
                .editor_navigation
                .palette_opacity(now, state.editor_ui.reduced_motion)?
        } else {
            1.0
        };
        Some(Self {
            opacity,
            scale: 0.98 + 0.02 * opacity,
            y_shift: 0.0,
        })
    }
}

pub(super) struct Surface {
    pub view: View,
    pub card: Rect,
    pub body: Rect,
    pub rows: Vec<Row>,
    pub first: usize,
    pub capacity: usize,
    pub offset: f32,
    pub max_offset: f32,
    pub headings: Vec<(Group, Rect)>,
    slots: Vec<Rect>,
}

impl Surface {
    pub fn new(state: &EditorState, view: View, w: f32, h: f32) -> Option<Self> {
        let nav = &state.editor_ui.editor_navigation;
        let rows = rows(state, view);
        let (card, body) = match view {
            View::Commands => {
                let width = (w - 2.0 * PALETTE_EDGE).clamp(0.0, 560.0);
                let y = (0.14 * h).max(PALETTE_EDGE);
                let height = (h - y - PALETTE_EDGE).clamp(0.0, 448.0);
                let card = Rect::xywh((w - width) * 0.5, y, width, height);
                (card, header_body(card, 48.0))
            }
            View::Layers => {
                let width = (w - 2.0 * EDGE).clamp(0.0, 280.0);
                let y = geometry::EDITOR_PANEL_TOP.min((h - 44.0 - EDGE).max(EDGE));
                let body_h = if rows.is_empty() {
                    65.0
                } else {
                    rows.len().min(12) as f32 * FIND_ROW + 12.0
                };
                let height = (44.0 + body_h).min((h - y - EDGE).max(0.0));
                let card = Rect::xywh(w - width - EDGE, y, width, height);
                (card, header_body(card, 44.0))
            }
            View::Zoom => {
                let anchor = geometry::status_bar_rect(state, w, h)?;
                let width = (w - 2.0 * EDGE).clamp(0.0, 188.0);
                let bottom = anchor.origin.y - 4.0;
                let height =
                    (rows.len() as f32 * ZOOM_ROW + ZOOM_PAD * 2.0).min((bottom - EDGE).max(0.0));
                let x = (anchor.origin.x + anchor.size.x - width)
                    .clamp(EDGE, (w - width - EDGE).max(EDGE));
                let y = bottom - height;
                let card = Rect::xywh(x, y, width, height);
                (card, card)
            }
        };
        if card.size.x <= 0.0 || card.size.y <= 0.0 {
            return None;
        }
        let mut headings = Vec::new();
        let mut slots = Vec::with_capacity(rows.len());
        let (first, capacity, offset, max_offset) = if view == View::Commands {
            let mut last_group = None;
            let mut y = body.origin.y + 4.0;
            for row in &rows {
                if let Some(group) = row.group.filter(|group| Some(*group) != last_group) {
                    headings.push((
                        group,
                        Rect::xywh(card.origin.x + 16.0, y, card.size.x - 32.0, 26.0),
                    ));
                    y += 26.0;
                    last_group = Some(group);
                }
                slots.push(Rect::xywh(
                    card.origin.x + 6.0,
                    y,
                    (card.size.x - 12.0).max(0.0),
                    COMMAND_ROW,
                ));
                y += COMMAND_ROW;
            }
            let max_offset = (y + 6.0 - (body.origin.y + body.size.y)).max(0.0);
            (0, 0, nav.palette_scroll.clamp(0.0, max_offset), max_offset)
        } else {
            let (height, padding, cap) = if view == View::Layers {
                (FIND_ROW, 6.0, 12)
            } else {
                (ZOOM_ROW, ZOOM_PAD, rows.len())
            };
            let capacity =
                (((body.size.y - 2.0 * padding) / height).floor().max(1.0) as usize).min(cap);
            let first = nav.first.min(rows.len().saturating_sub(capacity));
            for i in 0..rows.len() {
                slots.push(Rect::xywh(
                    card.origin.x + padding,
                    body.origin.y + padding + (i as f32 - first as f32) * height,
                    (card.size.x - 2.0 * padding).max(0.0),
                    height,
                ));
            }
            (first, capacity, 0.0, 0.0)
        };
        Some(Self {
            view,
            card,
            body,
            rows,
            first,
            capacity,
            offset,
            max_offset,
            headings,
            slots,
        })
    }

    pub fn row_rect(&self, index: usize) -> Rect {
        self.scrolled(self.slots[index])
    }

    pub fn visible_row_rect(&self, index: usize) -> Option<Rect> {
        if self.view != View::Commands && !(self.first..self.first + self.capacity).contains(&index)
        {
            return None;
        }
        intersection(self.body, self.row_rect(index))
    }

    pub fn scrolled(&self, rect: Rect) -> Rect {
        Rect {
            origin: rect.origin - Point2D::new(0.0, self.offset),
            ..rect
        }
    }

    pub fn hovered_index(&self, point: Point2D) -> Option<usize> {
        if !self.body.contains(point) {
            return None;
        }
        (0..self.slots.len()).find(|&index| {
            self.visible_row_rect(index)
                .is_some_and(|r| r.contains(point))
        })
    }

    pub fn keep_visible(&self, row: usize) -> f32 {
        let r = self.row_rect(row);
        let above = (r.origin.y - self.body.origin.y - 4.0).min(0.0);
        let below = (r.origin.y + r.size.y + 4.0 - self.body.origin.y - self.body.size.y).max(0.0);
        (self.offset + above + below).clamp(0.0, self.max_offset)
    }

    pub fn close_rect(&self) -> Rect {
        Rect::xywh(
            self.card.origin.x + self.card.size.x - 38.0,
            self.card.origin.y + 8.0,
            28.0,
            28.0,
        )
    }

    pub fn input_rect(&self) -> Rect {
        let trailing = match self.view {
            View::Commands => 16.0,
            View::Layers if self.rows.is_empty() => 46.0,
            View::Layers => 86.0 + self.rows.len().ilog10() as f32 * 12.0,
            View::Zoom => 0.0,
        };
        let inset = if self.view == View::Commands {
            42.0
        } else {
            40.0
        };
        Rect::xywh(
            self.card.origin.x + inset,
            self.card.origin.y,
            (self.card.size.x - inset - trailing).max(0.0),
            self.body.origin.y - self.card.origin.y,
        )
    }

    pub fn pivot(&self) -> Point2D {
        // The palette scales around its top edge. The Zoom popover instead
        // stays attached to the status controls below it.
        let y = if self.view == View::Zoom {
            self.card.size.y
        } else {
            0.0
        };
        self.card.origin + Point2D::new(self.card.size.x * 0.5, y)
    }

    pub fn scale_rect(&self, rect: Rect, scale: f32) -> Rect {
        let pivot = self.pivot();
        Rect {
            origin: pivot + (rect.origin - pivot) * scale,
            size: rect.size * scale,
        }
    }

    pub fn present_rect(&self, rect: Rect, motion: Motion) -> Rect {
        let mut rect = self.scale_rect(rect, motion.scale);
        rect.origin.y += motion.y_shift;
        rect
    }

    pub fn unscale(&self, point: Point2D, motion: Motion) -> Point2D {
        let pivot = self.pivot();
        pivot + (point - pivot - Point2D::new(0.0, motion.y_shift)) / motion.scale
    }
}

fn header_body(card: Rect, header: f32) -> Rect {
    let header = header.min(card.size.y);
    Rect::xywh(
        card.origin.x,
        card.origin.y + header,
        card.size.x,
        card.size.y - header,
    )
}

fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let origin = a.origin.max(b.origin);
    let end = (a.origin + a.size).min(b.origin + b.size);
    let size = end - origin;
    (size.x > 0.0 && size.y > 0.0).then_some(Rect { origin, size })
}
