//! Paint the professional Layers parent menu, not the legacy canvas menu.

use super::{Color, LayerContextAction, LayerContextMenu, PaintCx, Point2D, Rect, GROUP_GAP};
use crate::widgets::{ai_chat_panel_controls::draw_label, ai_chat_panel_footer::fit_footer_label};
use crate::widgets::{icons::draw_icon, text_metrics::measure_chrome};

pub(super) fn paint(menu: &LayerContextMenu, cx: &mut PaintCx<'_>, rect: Rect) {
    let theme = &menu.theme;
    let dark = theme.background.r < 0.5;
    for (y, spread, blur) in [(10.0, 3.0, 15.0), (4.0, 4.0, 6.0)] {
        let shadow = Rect {
            origin: rect.origin + Point2D::new(spread, y + spread),
            size: rect.size - Point2D::splat(spread * 2.0),
        };
        cx.backend
            .fill_drop_shadow(shadow, 8.0, blur, Color::rgb_u8(0, 0, 0).with_alpha(0.1));
    }
    cx.backend.fill_round_rect(rect, 8.0, theme.popover);
    for (index, row) in menu.rows.iter().copied().enumerate() {
        let slot = menu.row_rect(index);
        if menu.gap_before(index) != 0.0 {
            let y = slot.origin.y - GROUP_GAP * 0.5;
            cx.backend.stroke_line(
                Point2D::new(rect.origin.x, y),
                Point2D::new(rect.origin.x + rect.size.x, y),
                if dark {
                    Color::rgb_u8(32, 32, 32)
                } else {
                    theme.border
                },
                1.0,
            );
        }
        let inside_child = match row.action {
            LayerContextAction::CopyAs => menu.copy_item_focused,
            LayerContextAction::LayerTools => menu.tool_item_focused,
            LayerContextAction::Settings => menu.settings_item_focused,
            _ => false,
        };
        let enabled = menu.enabled(row.action);
        let selected =
            !inside_child && enabled && menu.key_row.or(menu.state.menu.hover) == Some(index);
        if selected {
            cx.backend
                .fill_round_rect(slot, 6.0, Color::rgb_u8(59, 130, 246));
        }
        let bright = Color::rgb_u8(255, 255, 255);
        let accent = if dark {
            Color::rgb_u8(248, 113, 113)
        } else {
            theme.destructive
        };
        let ink = if !enabled {
            theme.muted_foreground.with_alpha(0.65)
        } else if row.destructive {
            accent
        } else if selected {
            bright
        } else {
            theme.foreground
        };
        let hint_ink = if selected {
            bright.with_alpha(0.7)
        } else {
            theme.muted_foreground
        };
        let end = slot.origin.x + slot.size.x - 8.0;
        let mut trailing = 0.0;
        if let Some((hint, _)) = row.action.shortcut().filter(|_| enabled) {
            let width = measure_chrome(cx.backend, hint, 12.0);
            draw_label(cx, hint, 12.0, hint_ink, end - width, slot.origin.y + 18.0);
            trailing = width + 8.0;
        } else if row.action.disclosure() {
            draw_icon(
                cx.backend,
                row.icon,
                Point2D::new(end - 14.0, slot.origin.y + 7.0),
                14.0,
                hint_ink,
                1.5,
            );
            trailing = 22.0;
        }
        let name = row.label(menu.locale);
        let label = fit_footer_label(cx.backend, name, 12.0, slot.size.x - 16.0 - trailing);
        draw_label(
            cx,
            &label,
            12.0,
            ink,
            slot.origin.x + 8.0,
            slot.origin.y + 18.0,
        );
    }
    cx.backend.stroke_round_rect(
        rect,
        8.0,
        if dark {
            Color::rgb_u8(61, 61, 63)
        } else {
            theme.border
        },
        1.0,
    );
}
