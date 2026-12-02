//! The slides rail's bottom action bar — `▷ Present` and
//! `Export PDF ⌄` — and the dropdown the second one opens.
//!
//! Split out of `slides_panel.rs` at the 800-line ceiling. The bar is
//! the panel's only permanently-visible control surface, so it is
//! pinned to the rail's bottom edge and never scrolls. The shared layout
//! stops the list's clip at the bar so it cannot cover the actions.
//!
//! The dropdown is anchored to Export, opens below when the viewport
//! allows it and flips above the trigger otherwise. The same layout
//! supplies paint, hit-testing and semantic bounds, including clipping.

use jian_widgets::centered_text_baseline_y;
use op_editor_core::SlidesPanelTarget;

use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::menu_paint;
use crate::widgets::text_metrics;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, TextLayout, Theme};

/// Height of the bar pinned to the rail's bottom edge.
pub const ACTION_BAR_HEIGHT: f32 = 48.0;
/// Height of the two buttons inside it.
const BUTTON_H: f32 = 32.0;
const TOUCH_BUTTON_H: f32 = 44.0;
const BUTTON_INSET: f32 = 8.0;
const EXPORT_EXTRA: f32 = 8.0;
/// Gap between the two buttons.
const BUTTON_GAP: f32 = 6.0;
const BUTTON_RADIUS: f32 = 6.0;
const LABEL_FONT: f32 = 13.0;
const PLAY_ICON: f32 = 13.0;
const LABEL_GAP: f32 = 6.0;
/// The dropdown chevron on the export button, and the gap before it.
const CHEVRON_SIZE: f32 = 12.0;
const CHEVRON_GAP: f32 = 4.0;
/// Padding inside a button, either side of its content.
const BUTTON_PAD_X: f32 = 8.0;

/// Height of a desktop dropdown row, before viewport constraints.
const MENU_ROW_H: f32 = 31.5;
const MIN_MENU_ROW_H: f32 = 17.0;
const MENU_PAD: f32 = 5.0;
const MENU_TEXT_INSET: f32 = 6.0;
const MENU_RADIUS: f32 = 8.0;
/// Gap between the menu's bottom edge and the bar it hangs off.
const MENU_GAP: f32 = 4.0;
/// The dropdown's two rows, top to bottom.
const MENU_ROWS: [SlidesPanelTarget; 2] = [
    SlidesPanelTarget::ExportAllSlides,
    SlidesPanelTarget::ExportSelectedSlides,
];

/// Whether this build can export a SUBSET of a deck to PDF.
///
/// True on every host. `op_host_services::export_pdf::export_deck_pdf_boards`
/// writes the slide-per-page deck restricted to a board list, and
/// `FileAction::ExportDeckPdfSelection` carries the request to it — the
/// desktop resolves the boards at save time, the browser posts them to the
/// daemon (its selection cannot survive the document round-trip, so the ids
/// travel as data).
///
/// Kept as a function rather than inlined `true` because the row's other
/// gate — "is anything selected" — is a different question, and the two
/// should stay separately answerable: a host that one day cannot export
/// (no daemon reachable, say) turns THIS off without touching the
/// selection rule, and the widget, hit-test and tests already run both
/// ways.
pub fn selected_slides_export_supported() -> bool {
    true
}

/// Where the bar's two buttons and the open dropdown's rows sit.
///
/// One struct built once per event and per paint, so a button's painted
/// rect and its click target are the same rect by construction.
#[derive(Debug, Clone, PartialEq)]
pub struct SlidesActionLayout {
    /// The bar itself, pinned to the rail's bottom edge.
    pub bar: Rect,
    /// The `▷ Present` button.
    pub present: Rect,
    /// The `Export PDF ⌄` button.
    pub export: Rect,
    /// The dropdown's surface, when it is open.
    pub menu: Option<Rect>,
    menu_row_height: f32,
    /// How many of the listed slides the selection covers. Drives the
    /// `(N)` in the second row's label, live at every count including 0.
    pub selected_slides: usize,
    /// Whether the "export selected" row can be hovered and activated —
    /// see [`selected_slides_export_supported`] and
    /// [`SlidesActionState`].
    pub selected_enabled: bool,
}

/// What the panel's owner knows about the bar that its geometry cannot
/// work out for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlidesActionState {
    pub export_menu_open: bool,
    /// Slides covered by the current selection.
    pub selected_slides: usize,
    /// Whether a subset export exists to route the second row to. Passed
    /// in rather than read from [`selected_slides_export_supported`]
    /// directly so tests can cover both supported and disabled states.
    pub selected_export_supported: bool,
}

impl SlidesActionLayout {
    pub fn new(
        panel: Rect,
        list_top: f32,
        viewport_bottom: f32,
        touch: bool,
        actions: SlidesActionState,
    ) -> Self {
        use super::slides_panel::bottom;
        let bar_h = bar_height(touch);
        let button_h = if touch { TOUCH_BUTTON_H } else { BUTTON_H };
        let bar = Rect::xywh(panel.origin.x, bottom(panel) - bar_h, panel.size.x, bar_h);
        let inner = (bar.size.x - BUTTON_INSET * 2.0 - BUTTON_GAP).max(0.0);
        let present_w = ((inner - EXPORT_EXTRA) / 2.0).max(0.0);
        let x = bar.origin.x + BUTTON_INSET;
        let y = bar.origin.y + (bar_h - button_h) / 2.0;
        let present = Rect::xywh(x, y, present_w, button_h);
        let export = Rect::xywh(x + present_w + BUTTON_GAP, y, inner - present_w, button_h);

        let selected_enabled = actions.selected_slides > 0 && actions.selected_export_supported;
        let row_h = if touch { TOUCH_BUTTON_H } else { MENU_ROW_H };
        let wanted_h = MENU_PAD * 2.0 + row_h * MENU_ROWS.len() as f32;
        let below = bottom(export) + MENU_GAP;
        let above = export.origin.y - MENU_GAP;
        let lower_room = (viewport_bottom - super::editor_workspace::INSET - below).max(0.0);
        let upper_room = (above - list_top).max(0.0);
        let opens_below =
            lower_room >= wanted_h || (upper_room < wanted_h && lower_room > upper_room);
        let (top, height) = if opens_below {
            (below, wanted_h.min(lower_room))
        } else {
            (above - wanted_h.min(upper_room), wanted_h.min(upper_room))
        };
        // Fit localised labels independently of the split buttons, keeping
        // the right edge within the rail. Stable English reference is ~176.
        let w = (export.size.x - BUTTON_GAP)
            .max(176.0)
            .min((panel.size.x - BUTTON_INSET * 2.0).max(0.0));
        let menu_x = export
            .origin
            .x
            .min(panel.origin.x + panel.size.x - BUTTON_INSET - w);
        let menu = (actions.export_menu_open
            && height >= MENU_PAD * 2.0 + MIN_MENU_ROW_H * MENU_ROWS.len() as f32)
            .then(|| Rect::xywh(menu_x, top, w, height));
        let menu_row_height = ((height - MENU_PAD * 2.0) / MENU_ROWS.len() as f32).max(0.0);
        Self {
            bar,
            present,
            export,
            menu,
            menu_row_height,
            selected_slides: actions.selected_slides,
            selected_enabled,
        }
    }

    /// Rect of dropdown row `index`, top to bottom. `None` when the menu
    /// is closed or the index is past its rows.
    pub fn menu_row_rect(&self, index: usize) -> Option<Rect> {
        let menu = self.menu?;
        (index < MENU_ROWS.len()).then(|| {
            Rect::xywh(
                menu.origin.x + MENU_PAD,
                menu.origin.y + MENU_PAD + index as f32 * self.menu_row_height,
                (menu.size.x - 2.0 * MENU_PAD).max(0.0),
                self.menu_row_height,
            )
        })
    }

    /// Whether `point` is on the open dropdown's own surface — rows AND
    /// the chrome around them.
    ///
    /// The hit-test uses this to STOP: the menu covers the thumbnails,
    /// so a press on its padding must be swallowed rather than fall
    /// through to whichever slide row happens to be underneath.
    pub fn over_menu(&self, point: Point2D) -> bool {
        self.menu.is_some_and(|menu| contains(menu, point))
    }

    /// Which dropdown row `point` lands on. `None` for menu chrome and
    /// for a row that is disabled — a disabled row is not a target, so
    /// it neither highlights on hover nor activates on release.
    pub fn menu_row_at(&self, point: Point2D) -> Option<SlidesPanelTarget> {
        MENU_ROWS.iter().enumerate().find_map(|(index, row)| {
            let rect = self.menu_row_rect(index)?;
            if !contains(rect, point) || !self.row_enabled(*row) {
                return None;
            }
            Some(*row)
        })
    }

    /// Which of the bar's own controls `point` lands on.
    pub fn button_at(&self, point: Point2D) -> Option<SlidesPanelTarget> {
        if contains(self.present, point) {
            return Some(SlidesPanelTarget::Present);
        }
        contains(self.export, point).then_some(SlidesPanelTarget::ExportMenu)
    }

    pub(super) fn row_enabled(&self, row: SlidesPanelTarget) -> bool {
        match row {
            SlidesPanelTarget::ExportSelectedSlides => self.selected_enabled,
            _ => true,
        }
    }
}

/// The labels the bar and its dropdown paint, resolved by the caller so
/// this module stays free of i18n — same discipline as the tab row.
#[derive(Debug, Clone, Copy)]
pub struct SlidesActionLabels<'a> {
    pub present: &'a str,
    pub export: &'a str,
    pub export_all: &'a str,
    /// Already has its `{{count}}` substituted.
    pub export_selected: &'a str,
}

pub(super) fn bar_height(touch: bool) -> f32 {
    if touch {
        56.0
    } else {
        ACTION_BAR_HEIGHT
    }
}

/// Paint the footer, on the same surface as the title and scroller.
pub fn paint_bar(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &SlidesActionLayout,
    labels: SlidesActionLabels<'_>,
    hover: Option<SlidesPanelTarget>,
    focus: Option<SlidesPanelTarget>,
) {
    paint_present_button(cx, theme, layout, labels.present, hover);
    paint_export_button(cx, theme, layout, labels.export, hover);
    let rect = match focus {
        Some(SlidesPanelTarget::Present) => layout.present,
        Some(SlidesPanelTarget::ExportMenu) => layout.export,
        _ => return,
    };
    super::slides_panel::paint_focus(cx, rect, BUTTON_RADIUS, theme);
}

/// Paint at the overlay tier, outside the dock and scroller clips.
pub fn paint_menu(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &SlidesActionLayout,
    labels: SlidesActionLabels<'_>,
    hover: Option<SlidesPanelTarget>,
    focus: Option<SlidesPanelTarget>,
) {
    let Some(menu) = layout.menu else {
        return;
    };
    let (surface, border) = theme.editor_panel_colors();
    cx.backend.fill_round_rect(menu, MENU_RADIUS, surface);
    cx.backend.stroke_round_rect(menu, MENU_RADIUS, border, 1.0);
    for (index, row) in MENU_ROWS.iter().enumerate() {
        let Some(rect) = layout.menu_row_rect(index) else {
            continue;
        };
        cx.backend.save();
        cx.backend.clip_rect(rect);
        let enabled = layout.row_enabled(*row);
        if enabled && hover == Some(*row) {
            menu_paint::paint_row_tint(
                cx,
                theme,
                rect.origin.x,
                rect.origin.y,
                rect.size.x,
                rect.size.y,
            );
        }
        let label = match row {
            SlidesPanelTarget::ExportSelectedSlides => labels.export_selected,
            _ => labels.export_all,
        };
        // A disabled row reads as unavailable rather than absent: it is
        // what tells the user that selecting slides is the missing step.
        let color = if enabled {
            theme.foreground
        } else {
            fade(theme.muted_foreground, 0.55)
        };
        let (label, font) = fit_label(cx, label, 400, rect.size.x - MENU_TEXT_INSET * 2.0);
        cx.backend.draw_text(
            &TextLayout::single_run(&label, "system-ui", font, color.to_jian(), Point2D::ZERO),
            Point2D::new(
                rect.origin.x + MENU_TEXT_INSET,
                centered_text_baseline_y(rect, font),
            ),
        );
        if focus == Some(*row) {
            super::slides_panel::paint_focus(cx, rect, BUTTON_RADIUS, theme);
        }
        cx.backend.restore();
    }
}

/// A ghost button with a centred play icon and label.
fn paint_present_button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &SlidesActionLayout,
    label: &str,
    hover: Option<SlidesPanelTarget>,
) {
    let button = layout.present;
    if button.size.x <= 0.0 {
        return;
    }
    if hover == Some(SlidesPanelTarget::Present) {
        cx.backend
            .fill_round_rect(button, BUTTON_RADIUS, theme.button_hover);
    }
    cx.backend.save();
    cx.backend.clip_rect(button);
    let label = crate::widgets::file_menu::truncate_to_width(
        cx,
        label,
        LABEL_FONT,
        (button.size.x - BUTTON_PAD_X * 2.0 - PLAY_ICON - LABEL_GAP).max(0.0),
    );
    let label_w = text_metrics::measure_chrome_weighted(cx.backend, &label, LABEL_FONT, 600);
    let content_w = PLAY_ICON + LABEL_GAP + label_w;
    let icon_x = button.origin.x + (button.size.x - content_w) / 2.0;
    draw_icon(
        cx.backend,
        Icon::Play,
        Point2D::new(icon_x, button.origin.y + (button.size.y - PLAY_ICON) / 2.0),
        PLAY_ICON,
        theme.foreground.with_alpha(0.78),
        1.6,
    );
    if !label.is_empty() {
        cx.backend.draw_text(
            &TextLayout::single_run(
                &label,
                "system-ui",
                LABEL_FONT,
                theme.foreground.with_alpha(0.78).to_jian(),
                Point2D::ZERO,
            )
            .with_font_weight(600),
            Point2D::new(
                icon_x + PLAY_ICON + LABEL_GAP,
                centered_text_baseline_y(button, LABEL_FONT),
            ),
        );
    }
    cx.backend.restore();
}

/// The export label and its disclosure anchor occupy opposite ends.
fn paint_export_button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &SlidesActionLayout,
    label: &str,
    hover: Option<SlidesPanelTarget>,
) {
    let button = layout.export;
    if button.size.x <= 0.0 {
        return;
    }
    // Held open counts as engaged, not just hovered: the button is the
    // menu's anchor and has to look pressed while the menu is showing.
    let lit = hover == Some(SlidesPanelTarget::ExportMenu) || layout.menu.is_some();
    if lit {
        cx.backend
            .fill_round_rect(button, BUTTON_RADIUS, theme.button_hover);
    }
    cx.backend.save();
    cx.backend.clip_rect(button);
    let compact = button.size.x < 112.0;
    let inset = if compact { 5.0 } else { 12.0 };
    let tail = if compact { 6.0 } else { BUTTON_PAD_X };
    let chevron = if compact { 10.0 } else { CHEVRON_SIZE };
    let gap = if compact { 3.0 } else { CHEVRON_GAP };
    let available = button.size.x - inset - tail - chevron - gap;
    let (label, font) = fit_label(cx, label, 600, available);
    let text_x = button.origin.x + inset;
    if !label.is_empty() {
        cx.backend.draw_text(
            &TextLayout::single_run(
                &label,
                "system-ui",
                font,
                theme.foreground.with_alpha(0.78).to_jian(),
                Point2D::ZERO,
            )
            .with_font_weight(600),
            Point2D::new(text_x, centered_text_baseline_y(button, font)),
        );
    }
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        Point2D::new(
            button.origin.x + button.size.x - tail - chevron,
            button.origin.y + (button.size.y - chevron) / 2.0,
        ),
        chevron,
        theme.muted_foreground,
        1.6,
    );
    cx.backend.restore();
}

/// Fit the actual glyphs (including the PDF selection count) before
/// resorting to ellipsis. The hit rect and the accessible label never
/// depend on the font or available pixel width.
fn fit_label(cx: &mut PaintCx<'_>, label: &str, weight: u16, available: f32) -> (String, f32) {
    let budget = available.max(0.0);
    let width = text_metrics::measure_chrome_weighted(cx.backend, label, LABEL_FONT, weight);
    const MIN_FONT: f32 = 11.0;
    let mut font = (LABEL_FONT * (budget / width.max(1.0))).clamp(MIN_FONT, LABEL_FONT);
    // Some host fonts quantize advances. Recheck the fitted size before
    // dropping the count or suffix from an otherwise legible label.
    while font > MIN_FONT
        && text_metrics::measure_chrome_weighted(cx.backend, label, font, weight) > budget
    {
        font = (font - 0.25).max(MIN_FONT);
    }
    let text = super::file_menu::truncate_to_width_measured(label, budget, |s| {
        text_metrics::measure_chrome_weighted(cx.backend, s, font, weight)
    });
    (text, font)
}

fn fade(color: Color, alpha: f32) -> Color {
    Color {
        a: color.a * alpha,
        ..color
    }
}

fn contains(rect: Rect, point: Point2D) -> bool {
    super::slides_panel::contains(rect, point)
}

#[cfg(test)]
#[path = "slides_panel_actions_tests.rs"]
mod slides_panel_actions_tests;
