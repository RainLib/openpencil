//! Viewport-space geometry for the Pen Shader family catalogue.
//! Calibrated against the R208 and R216 Chrome receipts.

use std::ops::Range;

use crate::{Point2D, Rect};

const BORDER: f32 = 1.0;
const VIEWPORT_TOP: f32 = 56.0;
const SCROLLER_PADDING: f32 = 8.0;
const SCROLLBAR_RESERVE: f32 = 10.0;
const CSS_GRID_UNIT: f32 = 64.0;

// Container widths, not window widths. Pen's content wrapper reserves space
// for the modal inset, panel border, scroll padding and scrollbar.
const TWO_FAMILY_COLUMNS_AT: f32 = 1200.0; // content width
const SIDE_BY_SIDE_AT: f32 = 640.0; // family width
const TWO_ACTION_COLUMNS_AT: f32 = 520.0; // tile width
const FOUR_ACTION_COLUMNS_AT: f32 = 800.0;
const TALL_ACTIONS_AT: f32 = 220.0;

const ACTION_INSET: f32 = 4.0;
const ACTION_PADDING: f32 = 4.0;
const ACTION_GAP: f32 = 2.0;
const ACTION_H: f32 = 20.0;
const SMALL_ACTION_H: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tile {
    Hero,
    /// Zero-based row-major index in the 2×2 detail grid.
    Variant(usize),
}

impl Tile {
    pub const ALL: [Self; 5] = [
        Self::Hero,
        Self::Variant(0),
        Self::Variant(1),
        Self::Variant(2),
        Self::Variant(3),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Example,
    AddFill,
    Effect,
    CopyFill,
}

impl Action {
    pub const ALL: [Self; 4] = [Self::Example, Self::AddFill, Self::Effect, Self::CopyFill];
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ActionMenu {
    pub bounds: Rect,
    /// Row-major and in the same order as `Action::ALL`.
    pub buttons: [Rect; 4],
}

impl ActionMenu {
    pub fn button(self, action: Action) -> Rect {
        self.buttons[action as usize]
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct FamilyRects {
    pub bounds: Rect,
    pub title: Rect,
    pub hero: Rect,
    /// Reserved space, not the caption's text bounds.
    pub hero_caption: Rect,
    pub variants: [Rect; 4],
    /// The first row uses the same caption reserve as the last row.
    pub variant_captions: [Rect; 4],
}

impl FamilyRects {
    pub fn tile(self, tile: Tile) -> Option<Rect> {
        match tile {
            Tile::Hero => Some(self.hero),
            Tile::Variant(index) => self.variants.get(index).copied(),
        }
    }
}

/// Geometry only. The owner decides which tiles/actions to expose and when
/// a hover menu is open. Rebuild after a resize, scroll, or registry change.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CatalogLayout {
    /// Scroller bounds including the scrollbar reserve.
    pub viewport: Rect,
    /// Clip for catalogue painting, hits, and visible accessibility bounds.
    pub clip: Rect,
    /// Inner content bounds including grid padding, already scroll-translated.
    pub content: Rect,
    /// CSSOM-style total scroller extent, including its padding.
    pub scroll_height: f32,
    pub scroll: f32,
    pub max_scroll: f32,
    pub family_columns: usize,
    family_count: usize,
    metrics: [FamilyMetrics; 2],
    top_padding: f32,
    row_height: f32,
    row_pitch: f32,
    last_row_height: f32,
}

impl CatalogLayout {
    pub fn new(panel: Rect, family_count: usize, scroll: f32) -> Self {
        let viewport = Rect::xywh(
            panel.origin.x + BORDER,
            panel.origin.y + VIEWPORT_TOP,
            (panel.size.x - 2.0 * BORDER).max(0.0),
            (panel.size.y - VIEWPORT_TOP - BORDER).max(0.0),
        );
        let clip = Rect::xywh(
            viewport.origin.x,
            viewport.origin.y,
            (viewport.size.x - SCROLLBAR_RESERVE).max(0.0),
            viewport.size.y,
        );
        let width = snap_down((clip.size.x - 2.0 * SCROLLER_PADDING).max(0.0));
        let side_padding = snap_down((width * 0.028).clamp(16.0, 64.0).min(width * 0.5));
        let top_padding = snap_down((width * 0.028).clamp(24.0, 64.0));
        let bottom_padding = snap_down((width * 0.043).clamp(40.0, 96.0));
        let row_gap = snap_down((width * 0.054).clamp(48.0, 120.0));
        let title_gap = snap_down((width * 0.018).clamp(20.0, 40.0));
        let family_columns = if width >= TWO_FAMILY_COLUMNS_AT { 2 } else { 1 };
        let column_gap = if family_columns == 2 {
            snap_down((width * 0.028).clamp(32.0, 64.0))
        } else {
            0.0
        };
        let inner_width = width - 2.0 * side_padding;
        let widths = if family_columns == 2 {
            split_columns(inner_width, column_gap)
        } else {
            [inner_width, 0.0]
        };
        let [left, right] = widths;
        let metrics = [
            FamilyMetrics::new(side_padding, left, title_gap),
            FamilyMetrics::new(side_padding + left + column_gap, right, title_gap),
        ];
        let row_height = if family_columns == 2 {
            metrics[0].height.max(metrics[1].height)
        } else {
            metrics[0].height
        };
        let row_pitch = row_height + row_gap;
        let row_count = family_count.div_ceil(family_columns);
        let last_row_height = if row_count == 0 {
            0.0
        } else if family_count.is_multiple_of(family_columns) {
            row_height
        } else {
            metrics[0].height
        };
        let content_height = top_padding
            + row_count.saturating_sub(1) as f32 * row_pitch
            + last_row_height
            + bottom_padding;
        let scroll_height = if family_count == 0 || inner_width == 0.0 {
            viewport.size.y
        } else {
            (content_height + 2.0 * SCROLLER_PADDING)
                .round()
                .max(viewport.size.y)
        };
        let max_scroll = scroll_height - viewport.size.y;
        let scroll = scroll.max(0.0).min(max_scroll);
        let content = Rect::xywh(
            viewport.origin.x + SCROLLER_PADDING,
            viewport.origin.y + SCROLLER_PADDING - scroll,
            width,
            content_height,
        );
        Self {
            viewport,
            clip,
            content,
            scroll_height,
            scroll,
            max_scroll,
            family_columns,
            family_count,
            metrics,
            top_padding,
            row_height,
            row_pitch,
            last_row_height,
        }
    }

    /// Returns even offscreen families for keyboard navigation and reveal.
    pub fn family(&self, index: usize) -> Option<FamilyRects> {
        if index >= self.family_count {
            return None;
        }
        let row = index / self.family_columns;
        let y = self.first_row_y() + row as f32 * self.row_pitch;
        let height = if row + 1 == self.row_count() {
            self.last_row_height
        } else {
            self.row_height
        };
        Some(self.metrics[index % self.family_columns].rects(self.content.origin.x, y, height))
    }

    /// Half-open index range for family rows intersecting the viewport.
    /// Individual tile/action rects can still be partly or fully clipped.
    pub fn visible_families(&self) -> Range<usize> {
        let Some(view) = self.clipped(self.content) else {
            return 0..0;
        };
        let rows = self.row_count();
        if rows == 0 {
            return 0..0;
        }
        let top = view.origin.y - self.first_row_y();
        let bottom = top + view.size.y;
        let end = ((bottom / self.row_pitch).ceil() as usize).min(rows);
        let start = (((top - self.row_height) / self.row_pitch).floor() + 1.0) as usize;
        // A partial last row can be a fraction shorter than a full one.
        let last_bottom = (rows - 1) as f32 * self.row_pitch + self.last_row_height;
        if end <= start || top >= last_bottom {
            return 0..0;
        }
        start * self.family_columns
            ..end
                .saturating_mul(self.family_columns)
                .min(self.family_count)
    }

    pub fn clipped(&self, rect: Rect) -> Option<Rect> {
        let x = self.clip.origin.x.max(rect.origin.x);
        let y = self.clip.origin.y.max(rect.origin.y);
        let w = right(self.clip).min(right(rect)) - x;
        let h = bottom(self.clip).min(bottom(rect)) - y;
        (w > 0.0 && h > 0.0).then_some(Rect::xywh(x, y, w, h))
    }

    pub fn tile_at(&self, point: Point2D) -> Option<(usize, Tile)> {
        if !contains(self.clip, point) {
            return None;
        }
        self.visible_families().find_map(|index| {
            let family = self.family(index)?;
            Tile::ALL
                .into_iter()
                .find(|&tile| family.tile(tile).is_some_and(|rect| contains(rect, point)))
                .map(|tile| (index, tile))
        })
    }

    pub fn actions(&self, index: usize, tile: Tile) -> Option<ActionMenu> {
        action_menu(self.family(index)?.tile(tile)?)
    }

    /// Query only the currently revealed menu. Gaps and clipping are not hits.
    pub fn action_at(&self, index: usize, tile: Tile, point: Point2D) -> Option<Action> {
        if !contains(self.clip, point) {
            return None;
        }
        let menu = self.actions(index, tile)?;
        Action::ALL
            .into_iter()
            .find(|&action| contains(menu.button(action), point))
    }

    /// Clamp the smallest scroll adjustment for an unclipped focus rect.
    /// If it is taller than the viewport, align its leading edge instead.
    pub fn scroll_to_reveal(&self, rect: Rect) -> f32 {
        let delta = if rect.origin.y < self.clip.origin.y || rect.size.y > self.clip.size.y {
            rect.origin.y - self.clip.origin.y
        } else {
            (bottom(rect) - bottom(self.clip)).max(0.0)
        };
        (self.scroll + delta).max(0.0).min(self.max_scroll)
    }

    fn first_row_y(&self) -> f32 {
        self.content.origin.y + self.top_padding
    }

    fn row_count(&self) -> usize {
        self.family_count.div_ceil(self.family_columns)
    }
}

#[derive(Debug, Clone, Copy)]
struct FamilyMetrics {
    x: f32,
    width: f32,
    title_h: f32,
    media_y: f32,
    hero_w: f32,
    hero_h: f32,
    hero_caption_h: f32,
    variant_x: f32,
    variant_y: f32,
    variant_gap_x: f32,
    variant_gap_y: f32,
    variant_widths: [f32; 2],
    variant_heights: [f32; 2],
    variant_row_h: f32,
    variant_caption_h: f32,
    height: f32,
}

impl FamilyMetrics {
    fn new(x: f32, width: f32, title_gap: f32) -> Self {
        let title_h = ((width * 0.043).clamp(28.0, 96.0) * CSS_GRID_UNIT).round() / CSS_GRID_UNIT;
        let media_y = title_h + title_gap;
        let gap = snap_down((width * 0.028).clamp(20.0, 64.0));
        let side_by_side = width >= SIDE_BY_SIDE_AT;
        let (hero_w, variants_w, variant_x) = if side_by_side {
            let [hero_w, variants_w] = split_columns(width, gap);
            (hero_w, variants_w, hero_w + gap)
        } else {
            (width, width, 0.0)
        };
        let hero_h = image_height(hero_w);
        // Reserve a one-line caption and credit. The measured catalog rows
        // use this reserve even when a paired section carries no credit.
        let hero_caption_h =
            caption_height(hero_w) + 4.0 + snap_down((hero_w * 0.0075).clamp(10.0, 16.0) * 1.375);
        let hero_bottom = media_y + hero_h + hero_caption_h;
        let variant_y = if side_by_side {
            media_y
        } else {
            hero_bottom + gap
        };
        let variant_gap_x = snap_down((width * 0.014).clamp(12.0, 32.0));
        let variant_gap_y = snap_down((width * 0.0125).clamp(14.0, 28.0));
        let variant_widths = split_columns(variants_w, variant_gap_x);
        let variant_heights = variant_widths.map(image_height);
        let variant_row_h = variant_heights[0].max(variant_heights[1]);
        let variant_caption_h = caption_height(variant_widths[0].max(variant_widths[1]));
        let variant_bottom = variant_y + 2.0 * (variant_row_h + variant_caption_h) + variant_gap_y;
        Self {
            x,
            width,
            title_h,
            media_y,
            hero_w,
            hero_h,
            hero_caption_h,
            variant_x,
            variant_y,
            variant_gap_x,
            variant_gap_y,
            variant_widths,
            variant_heights,
            variant_row_h,
            variant_caption_h,
            height: hero_bottom.max(variant_bottom),
        }
    }

    fn rects(self, content_x: f32, y: f32, height: f32) -> FamilyRects {
        let x = content_x + self.x;
        let hero = Rect::xywh(x, y + self.media_y, self.hero_w, self.hero_h);
        let variants = std::array::from_fn(|index| {
            let column = index % 2;
            let dx = if column == 0 {
                0.0
            } else {
                self.variant_widths[0] + self.variant_gap_x
            };
            let dy = if index < 2 {
                0.0
            } else {
                self.variant_row_h + self.variant_caption_h + self.variant_gap_y
            };
            Rect::xywh(
                x + self.variant_x + dx,
                y + self.variant_y + dy,
                self.variant_widths[column],
                self.variant_heights[column],
            )
        });
        FamilyRects {
            bounds: Rect::xywh(x, y, self.width, height),
            title: Rect::xywh(x, y, self.width, self.title_h),
            hero,
            hero_caption: caption_reserve(hero, self.hero_caption_h),
            variants,
            variant_captions: variants.map(|rect| caption_reserve(rect, self.variant_caption_h)),
        }
    }
}

fn action_menu(tile: Rect) -> Option<ActionMenu> {
    let columns = if tile.size.x >= FOUR_ACTION_COLUMNS_AT {
        4
    } else if tile.size.x >= TWO_ACTION_COLUMNS_AT {
        2
    } else {
        1
    };
    let rows = Action::ALL.len() / columns;
    let gaps_height = (rows - 1) as f32 * ACTION_GAP;
    let available_width =
        tile.size.x - 2.0 * (ACTION_INSET + ACTION_PADDING) - (columns - 1) as f32 * ACTION_GAP;
    if tile.size.y <= 0.0 || available_width <= 0.0 {
        return None;
    }
    let row_height = if tile.size.x >= TALL_ACTIONS_AT {
        ACTION_H
    } else {
        SMALL_ACTION_H
    };
    let menu_height = rows as f32 * row_height + gaps_height + 2.0 * ACTION_PADDING;
    let menu = Rect::xywh(
        tile.origin.x + ACTION_INSET,
        bottom(tile) - ACTION_INSET - menu_height,
        tile.size.x - 2.0 * ACTION_INSET,
        menu_height,
    );
    let buttons = std::array::from_fn(|index| {
        let column = index % columns;
        let start = snap_down(available_width * column as f32 / columns as f32);
        let end = snap_down(available_width * (column + 1) as f32 / columns as f32);
        let x = menu.origin.x + ACTION_PADDING + start + column as f32 * ACTION_GAP;
        let y =
            menu.origin.y + ACTION_PADDING + (index / columns) as f32 * (row_height + ACTION_GAP);
        Rect::xywh(x, y, end - start, row_height)
    });
    Some(ActionMenu {
        bounds: menu,
        buttons,
    })
}

fn caption_height(width: f32) -> f32 {
    8.0 + snap_down((width * 0.0085).clamp(11.0, 18.0) * 1.375)
}

fn snap_down(px: f32) -> f32 {
    (px * CSS_GRID_UNIT).floor() / CSS_GRID_UNIT
}

fn split_columns(width: f32, gap: f32) -> [f32; 2] {
    let available = (width - gap).max(0.0);
    let left = snap_down(available * 0.5);
    // Give the right grid track any odd 1/64 px remainder.
    [left, available - left]
}

fn image_height(width: f32) -> f32 {
    snap_down(width * 9.0 / 16.0)
}

fn caption_reserve(rect: Rect, height: f32) -> Rect {
    Rect::xywh(rect.origin.x, bottom(rect), rect.size.x, height)
}

fn right(rect: Rect) -> f32 {
    rect.origin.x + rect.size.x
}

fn bottom(rect: Rect) -> f32 {
    rect.origin.y + rect.size.y
}

fn contains(rect: Rect, point: Point2D) -> bool {
    point.x >= rect.origin.x
        && point.x < right(rect)
        && point.y >= rect.origin.y
        && point.y < bottom(rect)
}

#[cfg(test)]
#[path = "goodies_pen_catalog_layout_tests.rs"]
mod tests;
