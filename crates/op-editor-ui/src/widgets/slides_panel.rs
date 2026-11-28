//! Slides panel — the left rail's page-navigator tab.
//!
//! The dock contains a fixed title, a scrolling set of numbered boards,
//! and pinned Present/PDF actions. The visual list carries no duplicate
//! board labels, but its semantic tree names each authored board. Camera
//! framing and drag-to-reorder retain the shared deck behavior.
//!
//! Hosts paint thumbnails into the same fitted and clipped rects. Native
//! uses cached Skia rasters and CanvasKit paints the visible scene nodes;
//! both put the number, focus ring and drop indicator on top afterwards.
//! The PDF menu has its own overlay pass so it is not clipped by the dock.

use jian_core::scroll::ScrollState;
use jian_widgets::centered_text_baseline_y;
use op_editor_core::{NodeId, SlidesDrag, SlidesPanelTarget};

use crate::widgets::deck_boards::{reorder_target_index, BoardChip};
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::sidebar_navigation_chrome::{self, SidebarColors, TITLE_HEIGHT};
use crate::widgets::slides_panel_actions::{
    SlidesActionLabels, SlidesActionLayout, SlidesActionState,
};
use crate::widgets::text_metrics;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, TextLayout, Theme};

/// Height of the tab row that heads the rail.
pub const SLIDES_TAB_ROW_HEIGHT: f32 = 44.0;
/// Touch rail tab row. Its 4pt vertical insets leave 44pt tab targets.
pub const TOUCH_SLIDES_TAB_ROW_HEIGHT: f32 = 52.0;
/// Minimum width and height of every touch rail tab target.
pub const TOUCH_SLIDES_TAB_TARGET: f32 = 44.0;
/// Short alias used inside this module's geometry.
const TAB_ROW_HEIGHT: f32 = SLIDES_TAB_ROW_HEIGHT;
/// The rail's one gutter — the tab row starts where the session
/// selector, the Layers tree and the example pills do. The 12 px the
/// wider inset costs is handed back by the tighter per-tab padding
/// below, so the labels keep exactly the room they had.
const TAB_INSET_X: f32 = 16.0;
const TAB_INSET_Y: f32 = 5.0;
const TAB_RADIUS: f32 = 7.0;
const TAB_FONT: f32 = 13.0;
/// Glyph size for a tab in icon mode.
const TAB_ICON_SIZE: f32 = 14.0;
/// Padding inside a tab, around whatever it holds.
const TAB_PAD_X: f32 = 8.0;
/// Gap between text-mode tabs; they carry their own label widths now.
pub(crate) const TAB_GAP: f32 = 2.0;
/// Gap between a tab's glyph and its label, when it keeps one.
const TAB_ICON_GAP: f32 = 5.0;

/// Margin between the rail's edge and its cards.
pub(super) const ROW_PAD_X: f32 = 12.0;
/// The desktop reference holds three different aspect ratios in the same
/// 160px card and reserves 4px above and below their picture.
const CARD_PAD: f32 = 4.0;
const CARD_RADIUS: f32 = 10.0;
const LIST_PAD_Y: f32 = 12.0;
const ROW_GAP: f32 = 4.0;
const SCROLL_GUTTER: f32 = 10.0;
const SCROLL_MIN_THUMB: f32 = 24.0;
/// Hosts clip their rendered boards to the same radius as the plate.
pub const SLIDE_THUMB_RADIUS: f32 = 8.0;
const CHIP_H: f32 = 19.5;
const CHIP_PAD_X: f32 = 6.0;
const CHIP_INSET: f32 = 8.0;
const CHIP_FONT: f32 = 12.0;
/// Constant across dock widths; the picture shrinks on width constraint,
/// but the list and its drop slots still have a predictable rhythm.
pub const THUMB_BOX_H: f32 = 152.0;
/// Fallback board aspect (16:9) for a deck whose boards have no
/// resolvable bounds yet — the scene may not have been built when the
/// first frame paints.
pub const DEFAULT_BOARD_ASPECT: f32 = 16.0 / 9.0;
/// How far a press has to travel before it stops being a click. Matches
/// the canvas node-drag threshold so the two gestures feel the same.
pub const DRAG_THRESHOLD_PX: f32 = 3.0;
const DROP_BAR_H: f32 = 2.0;
const GHOST_ALPHA: f32 = 0.35;

#[path = "slides_panel_tabs.rs"]
mod tabs;

pub use tabs::{text_tabs_fit, SlidesPanelTabs, SlidesTabRow};

/// Where the slides tab's rows, list viewport and action bar sit.
///
/// Built once per event / per paint and shared by both, which is what
/// keeps a row's painted rect and its click target identical.
#[derive(Debug, Clone, PartialEq)]
pub struct SlidesPanelLayout {
    pub panel: Rect,
    pub tabs: SlidesPanelTabs,
    /// Title band and its bottom divider sit outside the scroller.
    pub title: Rect,
    /// The clipped, scrolling band the rows live in.
    pub list: Rect,
    /// The bar pinned to the rail's bottom edge, and everything on it.
    pub actions: SlidesActionLayout,
    /// How far the row stack is scrolled up.
    pub offset: f32,
    pub count: usize,
    /// The thumbnail BOX every row gets — the same for all of them (see
    /// `new`). Individual boards are letterboxed inside it.
    pub thumb_box: Point2D,
    /// Each board's picture size inside the box, in board order.
    thumbs: Vec<Point2D>,
}

impl SlidesPanelLayout {
    /// Lay the slides tab out inside `panel`.
    ///
    /// `aspects` is one width / height per board, in page order.
    ///
    /// Tabs are resolved by the caller. The list fits only in the space
    /// between the title band and the pinned, independently sized footer.
    pub fn new(
        panel: Rect,
        tabs: SlidesPanelTabs,
        aspects: &[f32],
        offset: f32,
        actions: SlidesActionState,
        viewport_bottom: f32,
    ) -> Option<Self> {
        let count = aspects.len();
        let title_y = panel.origin.y + tabs.row.size.y;
        let bar_top = bottom(panel) - super::slides_panel_actions::bar_height(tabs.touch());
        // On a short window keep at least one hit-testable slice of the
        // list. Compress the title only after preserving the footer.
        let room = bar_top - title_y;
        if room <= 0.0 {
            return None;
        }
        let title = Rect::xywh(
            panel.origin.x,
            title_y,
            panel.size.x,
            TITLE_HEIGHT.min(room * 0.4),
        );
        let list_top = bottom(title);
        let list = Rect::xywh(panel.origin.x, list_top, panel.size.x, bar_top - list_top);
        let overflow = stack_height(count) > list.size.y;
        let box_w = panel.size.x
            - (ROW_PAD_X + CARD_PAD) * 2.0
            - if overflow { SCROLL_GUTTER } else { 0.0 };
        if box_w <= 0.0 {
            return None;
        }
        let thumb_box = Point2D::new(box_w, THUMB_BOX_H);
        let thumbs = aspects.iter().map(|a| fit_into(thumb_box, *a)).collect();
        let mut layout = Self {
            panel,
            tabs,
            title,
            list,
            actions: SlidesActionLayout::new(
                panel,
                list_top,
                viewport_bottom,
                tabs.touch(),
                actions,
            ),
            offset: 0.0,
            count,
            thumb_box,
            thumbs,
        };
        layout.offset = offset.clamp(0.0, layout.max_scroll());
        Some(layout)
    }

    /// Height of one row: the card, which is the thumbnail box plus its
    /// padding. A constant — the same for every row, on every page, at
    /// every rail width.
    pub fn row_height(&self) -> f32 {
        THUMB_BOX_H + CARD_PAD * 2.0
    }

    /// Row pitch — a row plus the gap that follows it.
    fn row_stride(&self) -> f32 {
        self.row_height() + ROW_GAP
    }

    /// Total height of the row stack, including the trailing padding
    /// that keeps the last row clear of the footer.
    pub fn content_height(&self) -> f32 {
        stack_height(self.count)
    }

    /// How far the list can scroll.
    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.list.size.y).max(0.0)
    }

    /// Rect of row `index`, in screen space. Not clamped to the list: a
    /// row scrolled out of view still has a position, which is what lets
    /// the drag arithmetic work on rows the user cannot see.
    pub fn row_rect(&self, index: usize) -> Rect {
        Rect::xywh(
            self.list.origin.x + ROW_PAD_X,
            self.list.origin.y - self.offset + LIST_PAD_Y + index as f32 * self.row_stride(),
            self.thumb_box.x + CARD_PAD * 2.0,
            self.row_height(),
        )
    }

    pub fn card_rect(&self, index: usize) -> Rect {
        self.row_rect(index)
    }

    pub fn scrollbar_track(&self) -> Option<Rect> {
        (self.max_scroll() > 0.0).then(|| {
            Rect::xywh(
                self.list.origin.x + self.list.size.x - SCROLL_GUTTER,
                self.list.origin.y,
                SCROLL_GUTTER,
                self.list.size.y,
            )
        })
    }

    pub fn scrollbar_thumb(&self) -> Option<Rect> {
        let track = self.scrollbar_track()?;
        let thumb = ScrollState {
            offset: self.offset,
        }
        .thumb(
            track.size.y,
            self.content_height(),
            self.list.size.y,
            SCROLL_MIN_THUMB,
        )?;
        Some(Rect::xywh(
            track.origin.x + 2.0,
            track.origin.y + thumb.offset,
            track.size.x - 4.0,
            thumb.len,
        ))
    }

    pub fn scroll_to_thumb(&self, scroll: &mut ScrollState, top: f32) {
        if let Some(track) = self.scrollbar_track() {
            scroll.set_from_thumb(
                top - track.origin.y,
                track.size.y,
                self.content_height(),
                self.list.size.y,
                SCROLL_MIN_THUMB,
            );
        }
    }

    /// The same clipped row is used for painting eligibility and semantics.
    pub fn visible_row_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.count {
            return None;
        }
        let row = self.row_rect(index);
        let top = row.origin.y.max(self.list.origin.y);
        let bottom = bottom(row).min(bottom(self.list));
        (bottom > top).then(|| Rect::xywh(row.origin.x, top, row.size.x, bottom - top))
    }

    pub fn reveal_offset(&self, index: usize) -> f32 {
        let row = self.row_rect(index);
        let delta = if row.origin.y < self.list.origin.y || row.size.y > self.list.size.y {
            row.origin.y - self.list.origin.y
        } else {
            (bottom(row) - bottom(self.list)).max(0.0)
        };
        (self.offset + delta).clamp(0.0, self.max_scroll())
    }

    /// The fixed-size box row `index` gives its thumbnail — the card
    /// less its padding, the same shape in every row whatever the board
    /// inside it looks like.
    pub fn thumb_box_rect(&self, index: usize) -> Rect {
        let card = self.card_rect(index);
        Rect {
            origin: Point2D::new(card.origin.x + CARD_PAD, card.origin.y + CARD_PAD),
            size: self.thumb_box,
        }
    }

    /// The round slide-number chip on row `index`, riding the card's
    /// top-left corner over the thumbnail.
    pub fn chip_rect(&self, index: usize, ink_width: f32) -> Rect {
        let card = self.card_rect(index);
        Rect::xywh(
            card.origin.x + CHIP_INSET,
            card.origin.y + CHIP_INSET,
            (ink_width + CHIP_PAD_X * 2.0).min((card.size.x - CHIP_INSET).max(0.0)),
            CHIP_H,
        )
    }

    /// Where row `index`'s board actually paints: its own aspect scaled
    /// to fit [`Self::thumb_box_rect`] and centred in it. This is the
    /// rect a host blits its rendered board into, so the picture never
    /// stretches to a shape the board is not.
    ///
    /// **The box's height leads.** It is the fixed side, so a board
    /// normally fills the row's full height and takes whatever width its
    /// aspect asks for — a tall phone screen becomes a narrow strip
    /// centred in a wide card, which is exactly the reading a navigator
    /// wants. Width only takes over when the aspect would overrun the
    /// box, which is what stops a 16:9 board spilling out of a rail
    /// dragged to its minimum; it letterboxes there instead.
    pub fn thumb_rect(&self, index: usize) -> Rect {
        self.thumb_rect_in_slot(index, index)
    }

    fn thumb_rect_in_slot(&self, index: usize, slot: usize) -> Rect {
        let boxed = self.thumb_box_rect(slot);
        let size = self
            .thumbs
            .get(index)
            .copied()
            .unwrap_or_else(|| fit_into(self.thumb_box, DEFAULT_BOARD_ASPECT));
        Rect {
            origin: Point2D::new(
                boxed.origin.x + (boxed.size.x - size.x) / 2.0,
                boxed.origin.y + (boxed.size.y - size.y) / 2.0,
            ),
            size,
        }
    }

    /// The part of row `index`'s thumbnail that is inside the list
    /// band, or `None` when none of it is.
    ///
    /// A host blitting a rendered board MUST clip to this rather than to
    /// [`Self::thumb_rect`]: the widget clips its own placeholder to the
    /// band, so an unclipped blit would put the last row's picture over
    /// the footer while the placeholder under it stopped at the edge.
    pub fn visible_thumb_rect(&self, index: usize) -> Option<Rect> {
        self.thumbnail_in_slot(index, index).map(|(_, clip)| clip)
    }

    /// The board at `index`, fitted and clipped in the painted `slot`.
    pub fn thumbnail_in_slot(&self, index: usize, slot: usize) -> Option<(Rect, Rect)> {
        let thumb = self.thumb_rect_in_slot(index, slot);
        let top = thumb.origin.y.max(self.list.origin.y);
        let bottom = (thumb.origin.y + thumb.size.y).min(self.list.origin.y + self.list.size.y);
        (bottom > top).then(|| {
            (
                thumb,
                Rect::xywh(thumb.origin.x, top, thumb.size.x, bottom - top),
            )
        })
    }

    /// The rows with any part inside the list band, paired with their
    /// rects. Hosts render thumbnails for exactly these, so an
    /// off-screen slide never costs a raster.
    pub fn visible_rows(&self) -> Vec<(usize, Rect)> {
        let stride = self.row_stride();
        let start = ((self.offset - LIST_PAD_Y) / stride).floor().max(0.0) as usize;
        let end = ((self.offset + self.list.size.y - LIST_PAD_Y) / stride)
            .ceil()
            .max(0.0) as usize;
        (start..end.min(self.count))
            .filter_map(|index| self.visible_row_rect(index).map(|rect| (index, rect)))
            .collect()
    }

    /// Which row `point` lands on. Only the part of a row inside the
    /// band counts — a half-scrolled row must not be clickable where it
    /// is not painted.
    pub fn row_at(&self, point: Point2D) -> Option<usize> {
        if !contains(self.list, point) {
            return None;
        }
        let y = point.y - self.list.origin.y + self.offset - LIST_PAD_Y;
        if y < 0.0 {
            return None;
        }
        let index = (y / self.row_stride()) as usize;
        self.visible_row_rect(index)
            .filter(|rect| contains(*rect, point))
            .map(|_| index)
    }

    /// What `point` lands on anywhere in the panel.
    ///
    /// Reverse paint order, like every other hit-test in the app: the
    /// open export dropdown is drawn last and over the thumbnails, so it
    /// answers first — and it answers for its CHROME too, by returning
    /// `None` without falling through. A press on the menu's padding
    /// must not reach the slide row it happens to be covering.
    pub fn hit(&self, point: Point2D) -> Option<SlidesPanelTarget> {
        if self.actions.over_menu(point) {
            return self.actions.menu_row_at(point);
        }
        if let Some(tab) = self.tabs.hit(point) {
            return Some(tab);
        }
        if let Some(button) = self.actions.button_at(point) {
            return Some(button);
        }
        self.row_at(point).map(SlidesPanelTarget::Slide)
    }

    /// Whether `point` is anywhere on the panel. The press path uses
    /// this to decide the press is the panel's business and must not
    /// reach the surfaces below.
    pub fn contains_point(&self, point: Point2D) -> bool {
        contains(self.panel, point) || self.actions.over_menu(point)
    }

    /// The slot a row dropped at `pointer_y` would be inserted before,
    /// in the range `0..=count`. Counted from row CENTRES, so the drop
    /// flips as the dragged row passes the middle of its neighbour.
    pub fn insertion_slot(&self, pointer_y: f32) -> usize {
        let content_y = pointer_y - (self.list.origin.y - self.offset) - LIST_PAD_Y;
        ((content_y - self.row_height() / 2.0) / self.row_stride())
            .ceil()
            .clamp(0.0, self.count as f32) as usize
    }

    pub(super) fn owns_drop(&self, drag: SlidesDrag) -> bool {
        let point = Point2D::new(drag.pointer_x, drag.pointer_y);
        drag.started
            && drag.from < self.count
            && contains(self.list, point)
            && point.y < bottom(self.list)
            && !self
                .scrollbar_track()
                .is_some_and(|track| contains(track, point))
            && !self.actions.over_menu(point)
    }

    pub(super) fn drop_index(&self, drag: SlidesDrag) -> Option<usize> {
        if !self.owns_drop(drag) {
            return None;
        }
        reorder_target_index(drag.from, self.insertion_slot(drag.pointer_y))
    }

    /// Screen y of the bar marking `slot`, clamped into the band so it
    /// stays visible at either end of a scrolled list.
    fn drop_bar_y(&self, slot: usize) -> f32 {
        let content_y = if slot == 0 {
            LIST_PAD_Y - ROW_GAP / 2.0
        } else {
            LIST_PAD_Y + (slot - 1) as f32 * self.row_stride() + self.row_height() + ROW_GAP / 2.0
        };
        (self.list.origin.y - self.offset + content_y).clamp(
            self.list.origin.y,
            (bottom(self.list) - DROP_BAR_H).max(self.list.origin.y),
        )
    }
}

/// The panel, ready to paint.
pub struct SlidesPanel<'a> {
    /// Non-desktop navigators keep their existing camera highlight.
    pub(super) legacy_camera: Option<usize>,
    pub(super) document_selection_colors: bool,
    pub hover: Option<SlidesPanelTarget>,
    pub focus: Option<SlidesPanelTarget>,
    pub(super) projection: Option<(usize, usize)>,
    pub(super) ghost_slot: Option<usize>,
    pub(super) landing: Option<(usize, f32)>,
    /// Whether the host will paint a rendered board over the thumbnail
    /// plate. When it will not, the plate carries a faint slide glyph
    /// instead of staying empty — a bare plate reads as broken, and the
    /// chip already says which slide it is.
    pub thumbnails_supported: bool,
    /// The row's labels + availability — one description feeds the
    /// rects (`SlidesPanelTabs::new`) and this paint, so the pill laid
    /// out is the pill drawn.
    pub tabs: &'a SlidesTabRow<'a>,
    /// Labels for the bottom action bar and its dropdown.
    pub actions: SlidesActionLabels<'a>,
}

impl SlidesPanel<'_> {
    /// Map a painted slot to its authored board. Input and accessibility
    /// keep document order until the release actually commits the move.
    pub fn source_index(&self, slot: usize) -> usize {
        match self.projection {
            Some((from, to)) if slot == to => from,
            Some((from, to)) if (from..to).contains(&slot) => slot + 1,
            Some((from, to)) if slot > to && slot <= from => slot - 1,
            _ => slot,
        }
    }

    pub fn paint(
        &self,
        cx: &mut PaintCx<'_>,
        layout: &SlidesPanelLayout,
        theme: &Theme,
        chips: &[BoardChip],
        selection: &[NodeId],
    ) {
        let surface = if layout.tabs.workspace_strip {
            SidebarColors::new(theme).surface
        } else {
            theme.editor_panel_colors().0
        };
        cx.backend.fill_rect(layout.panel, surface);
        layout.tabs.paint(cx, theme, self.hover, self.tabs);
        sidebar_navigation_chrome::paint_title(
            cx,
            layout.title,
            self.tabs.slides_label,
            theme,
            layout.tabs.workspace_strip,
        );

        cx.backend.save();
        cx.backend.clip_rect(layout.list);
        for (slot, _) in layout.visible_rows() {
            let index = self.source_index(slot);
            let tone = self.row_surface(theme, chips, selection, index);
            self.paint_row(cx, theme, layout, slot, tone);
        }
        cx.backend.restore();
        if let Some(thumb) = layout.scrollbar_thumb() {
            cx.backend
                .fill_round_rect(thumb, 3.0, theme.foreground.with_alpha(0.25));
        }

        crate::widgets::slides_panel_actions::paint_bar(
            cx,
            theme,
            &layout.actions,
            self.actions,
            self.hover,
            self.focus,
        );
    }

    /// Everything that has to sit ON TOP of a thumbnail: the number
    /// chips, the ghost of a carried row, and the drop bar.
    ///
    /// **Every host calls this exactly once per frame, after
    /// [`Self::paint`] and after its own thumbnail blit** — that is the
    /// whole reason it is a second method rather than the tail of
    /// `paint`. The chip rides the card's top-left corner, which is
    /// inside the picture, so anything drawn here during `paint` would
    /// be buried by the board drawn between these two passes.
    ///
    /// Once per frame, not "at least once": the carried row's ghost is a
    /// translucent wash, so a second pass would darken it rather than
    /// leave it alone.
    pub fn paint_overlay(&self, cx: &mut PaintCx<'_>, layout: &SlidesPanelLayout, theme: &Theme) {
        cx.backend.save();
        cx.backend.clip_rect(layout.list);
        for (index, _) in layout.visible_rows() {
            let alpha = if self.ghost_slot == Some(index) {
                GHOST_ALPHA
            } else if let Some((_, progress)) = self.landing.filter(|(row, _)| *row == index) {
                GHOST_ALPHA + (1.0 - GHOST_ALPHA) * progress
            } else {
                1.0
            };
            if alpha < 1.0 {
                // Wash the card back towards the rail. Done here rather
                // than by fading each piece as it paints, because the
                // heaviest thing on a carried row is the host's blitted
                // board — which the widget never draws and so cannot
                // fade at the source.
                cx.backend.fill_round_rect(
                    layout.card_rect(index),
                    CARD_RADIUS,
                    fade(theme.editor_panel_colors().0, 1.0 - alpha),
                );
            }
            self.paint_number_chip(cx, layout, index, alpha);
            if self.focus == Some(SlidesPanelTarget::Slide(index)) {
                let ink = if self.document_selection_colors && theme.background.r >= 0.5 {
                    // Keep the outline distinct against the newly calibrated
                    // pale selected fill, not only against the white rail.
                    Color::rgb_u8(49, 115, 229)
                } else {
                    theme.ring
                };
                paint_focus_ink(cx, layout.card_rect(index), CARD_RADIUS, ink);
            }
        }
        if let Some((_, slot)) = self.projection {
            cx.backend.fill_round_rect(
                Rect {
                    origin: Point2D::new(layout.list.origin.x + ROW_PAD_X, layout.drop_bar_y(slot)),
                    size: Point2D::new(layout.card_rect(0).size.x, DROP_BAR_H),
                },
                DROP_BAR_H / 2.0,
                theme.primary,
            );
        }
        cx.backend.restore();
    }

    fn row_surface(
        &self,
        theme: &Theme,
        chips: &[BoardChip],
        selection: &[NodeId],
        index: usize,
    ) -> Color {
        let hovered = self.hover == Some(SlidesPanelTarget::Slide(index));
        if !self.document_selection_colors {
            return match (self.legacy_camera == Some(index), hovered) {
                (true, _) => theme.primary.with_alpha(0.18),
                (false, true) => theme.button_hover,
                (false, false) => theme.canvas_surface.with_alpha(0.30),
            };
        }
        let selected = chips
            .get(index)
            .is_some_and(|chip| selection.iter().any(|id| id.as_str() == chip.id.as_str()));
        // Opaque card pigments from settled R77 pixels. The surrounding
        // editor chrome, thumbnail and focus geometry remain independent.
        match (theme.background.r < 0.5, selected, hovered) {
            (true, true, _) => Color::rgb_u8(40, 55, 81),
            (true, false, true) => Color::rgb_u8(49, 49, 51),
            (true, false, false) => Color::rgb_u8(35, 34, 37),
            (false, true, _) => Color::rgb_u8(213, 228, 252),
            (false, false, true) => Color::rgb_u8(235, 235, 235),
            (false, false, false) => Color::rgb_u8(250, 250, 250),
        }
    }

    fn paint_row(
        &self,
        cx: &mut PaintCx<'_>,
        theme: &Theme,
        layout: &SlidesPanelLayout,
        index: usize,
        surface: Color,
    ) {
        let card = layout.card_rect(index);
        cx.backend.fill_round_rect(card, CARD_RADIUS, surface);
        // Thumbnail plate — the board's own fitted rect, not the box
        // around it, so it sits exactly where the host will blit. A tall
        // board gets a narrow plate rather than a wide one with its
        // picture floating inside. Recessed (the rail's own tone, darker
        // than the card) so an unfilled plate reads as a well.
        let thumb = layout.thumb_rect_in_slot(self.source_index(index), index);
        cx.backend
            .fill_round_rect(thumb, SLIDE_THUMB_RADIUS, theme.card);
        if !self.thumbnails_supported {
            // No renderer will cover this plate. The chip already names
            // the slide, so this is a texture, not a second label.
            let size = (thumb.size.y * 0.3).min(32.0);
            draw_icon(
                cx.backend,
                Icon::PresentationScreen,
                Point2D::new(
                    thumb.origin.x + (thumb.size.x - size) / 2.0,
                    thumb.origin.y + (thumb.size.y - size) / 2.0,
                ),
                size,
                fade(theme.muted_foreground, 0.4),
                1.5,
            );
        }
    }

    /// A content-sized, high-contrast number chip on the card.
    fn paint_number_chip(
        &self,
        cx: &mut PaintCx<'_>,
        layout: &SlidesPanelLayout,
        index: usize,
        alpha: f32,
    ) {
        let number = format!("{}", index + 1);
        let width = text_metrics::measure_chrome_weighted(cx.backend, &number, CHIP_FONT, 600);
        let chip = layout.chip_rect(index, width);
        if chip.size.x < width {
            return;
        }
        cx.backend
            .fill_round_rect(chip, 8.0, fade(CHIP_DISC, alpha));
        cx.backend.draw_text(
            &TextLayout::single_run(
                &number,
                "system-ui",
                CHIP_FONT,
                fade(CHIP_INK, alpha).to_jian(),
                Point2D::ZERO,
            )
            .with_font_weight(600),
            Point2D::new(
                chip.origin.x + (chip.size.x - width) / 2.0,
                centered_text_baseline_y(chip, CHIP_FONT),
            ),
        );
    }
}

// The chip can overlap document colors; keep its contrast independent of theme.
const CHIP_DISC: Color = Color::rgb_u8(24, 24, 27);
const CHIP_INK: Color = Color {
    r: 0.78,
    g: 0.78,
    b: 0.78,
    a: 1.0,
};

/// The largest `aspect`-shaped rectangle that fits inside `boxed`.
///
/// A non-finite or non-positive aspect falls back to 16:9 rather than
/// producing a NaN rect — an unresolved board still has to have somewhere
/// to paint, and the scene has not built one on the first frame after a
/// document opens.
fn fit_into(boxed: Point2D, aspect: f32) -> Point2D {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        DEFAULT_BOARD_ASPECT
    };
    let by_width = Point2D::new(boxed.x, boxed.x / aspect);
    if by_width.y <= boxed.y {
        by_width
    } else {
        Point2D::new(boxed.y * aspect, boxed.y)
    }
}

/// Inset to keep keyboard focus inside the same list/menu clip as its hit target.
pub(super) fn paint_focus(cx: &mut PaintCx<'_>, rect: Rect, radius: f32, theme: &Theme) {
    paint_focus_ink(cx, rect, radius, theme.ring);
}

fn paint_focus_ink(cx: &mut PaintCx<'_>, rect: Rect, radius: f32, ink: Color) {
    if rect.size.x > 2.0 && rect.size.y > 2.0 {
        cx.backend.stroke_round_rect(
            Rect::xywh(
                rect.origin.x + 1.0,
                rect.origin.y + 1.0,
                rect.size.x - 2.0,
                rect.size.y - 2.0,
            ),
            radius - 1.0,
            ink,
            1.5,
        );
    }
}

fn fade(color: Color, alpha: f32) -> Color {
    Color {
        a: color.a * alpha,
        ..color
    }
}

fn stack_height(count: usize) -> f32 {
    if count == 0 {
        0.0
    } else {
        LIST_PAD_Y * 2.0 + count as f32 * (THUMB_BOX_H + 2.0 * CARD_PAD + ROW_GAP) - ROW_GAP
    }
}

pub(super) fn bottom(rect: Rect) -> f32 {
    rect.origin.y + rect.size.y
}

pub(super) fn contains(rect: Rect, point: Point2D) -> bool {
    point.x >= rect.origin.x
        && point.x <= rect.origin.x + rect.size.x
        && point.y >= rect.origin.y
        && point.y <= rect.origin.y + rect.size.y
}

#[cfg(test)]
#[path = "slides_panel_tests.rs"]
mod slides_panel_tests;
