//! Paint shared by the professional Layers and Slides rail. These colors
//! belong to the left navigation, not the Inspector or the global palette.

use super::{file_menu, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout, Theme};
use jian_widgets::centered_text_baseline_y;

pub(super) const TITLE_HEIGHT: f32 = 48.0;
const TITLE_INSET: f32 = 16.0;
const TITLE_FONT: f32 = 13.0;

pub(super) struct SidebarColors {
    pub surface: Color,
    pub edge: Color,
    pub divider: Color,
    pub ink: Color,
    pub muted_ink: Color,
    pub tab_wash: Color,
    pub row_hover: Color,
    pub row_selected: Color,
    pub row_selected_ink: Color,
}

impl SidebarColors {
    pub fn new(theme: &Theme) -> Self {
        if theme.background.r < 0.5 {
            Self {
                surface: Color::rgb_u8(39, 39, 42),
                edge: Color::rgb_u8(55, 57, 63),
                divider: Color::rgb_u8(51, 51, 56),
                ink: Color::rgb_u8(200, 200, 200),
                muted_ink: Color::rgb_u8(161, 161, 170),
                tab_wash: Color::rgb_u8(61, 61, 63),
                row_hover: Color::rgb_u8(49, 49, 51),
                row_selected: Color::rgb_u8(40, 55, 81),
                row_selected_ink: Color::rgb_u8(191, 219, 254),
            }
        } else {
            let (surface, edge) = theme.editor_panel_colors();
            Self {
                surface,
                edge,
                divider: edge,
                ink: theme.foreground,
                muted_ink: theme.muted_foreground,
                tab_wash: theme.button_hover,
                row_hover: theme.button_hover,
                row_selected: theme.row_selected_primary,
                row_selected_ink: theme.primary,
            }
        }
    }

    pub fn tab_ink(&self, emphasized: f32) -> Color {
        let lerp = |a, b| a + (b - a) * emphasized;
        Color {
            r: lerp(self.muted_ink.r, self.ink.r),
            g: lerp(self.muted_ink.g, self.ink.g),
            b: lerp(self.muted_ink.b, self.ink.b),
            a: 1.0,
        }
    }
}

pub(super) fn paint_title(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    label: &str,
    theme: &Theme,
    workbench: bool,
) {
    let (ink, divider, lift) = if workbench {
        let colors = SidebarColors::new(theme);
        (colors.ink, colors.divider, 2.0)
    } else {
        (
            theme.foreground.with_alpha(0.78),
            theme.editor_panel_colors().1,
            0.0,
        )
    };
    if rect.size.y >= 24.0 {
        let label = file_menu::truncate_to_width(
            cx,
            label,
            TITLE_FONT,
            (rect.size.x - TITLE_INSET * 2.0).max(0.0),
        );
        cx.backend.draw_text(
            &TextLayout::single_run(
                &label,
                "system-ui",
                TITLE_FONT,
                ink.to_jian(),
                Point2D::ZERO,
            )
            .with_font_weight(600),
            Point2D::new(
                rect.origin.x + TITLE_INSET,
                centered_text_baseline_y(rect, TITLE_FONT) - lift,
            ),
        );
    }
    if rect.size.y >= 1.0 {
        cx.backend.fill_rect(
            Rect::xywh(
                rect.origin.x,
                rect.origin.y + rect.size.y - 1.0,
                rect.size.x,
                1.0,
            ),
            divider,
        );
    }
}
