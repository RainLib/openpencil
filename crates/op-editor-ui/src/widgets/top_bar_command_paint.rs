//! Compact identity and live Share controls for the native capsule.

use super::*;
use crate::widgets::top_bar_commands::COMMAND_LABEL_SIZE;

impl TopBar {
    pub(super) fn paint_desktop_account(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let button = B::OpenAccount;
        let ink = self.button_ink(cx, rect, button);
        if self.account.is_signed_in() {
            let mut avatar = rect;
            if rect.size.x >= 31.0 {
                avatar.size.x = 20.0;
                avatar.origin.x += (rect.size.x - 30.0) * 0.5;
                draw_icon(
                    cx.backend,
                    Icon::ChevronDown,
                    Point2D::new(avatar.origin.x + 21.0, rect.origin.y + 9.5),
                    9.0,
                    self.theme.muted_foreground,
                    1.4,
                );
            }
            paint_account_in_rect(cx, &self.theme, &self.account, avatar, false, false);
        } else {
            let pill = Rect::xywh(
                rect.origin.x + 1.0,
                rect.origin.y + 0.5,
                rect.size.x - 2.0,
                rect.size.y - 1.0,
            );
            cx.backend
                .stroke_round_rect(pill, 13.5, self.theme.border, 1.0);
            self.paint_command_caption(cx, rect, self.desktop_sign_in_label, Icon::User, ink);
        }
        self.paint_command_focus(cx, button, rect);
    }

    pub(super) fn paint_live_share(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let Some(label) = self.desktop_share_label else {
            return;
        };
        let button = B::OpenCollaboration;
        self.button_ink(cx, rect, button);
        self.paint_command_caption(cx, rect, label, Icon::Share, self.theme.foreground);
        self.paint_command_focus(cx, button, rect);
    }

    fn paint_command_caption(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        label: &str,
        icon: Icon,
        ink: Color,
    ) {
        let text_w = text_metrics::measure_chrome(cx.backend, label, COMMAND_LABEL_SIZE);
        if rect.size.x >= 34.0 && text_w + 3.0 <= rect.size.x {
            let x = rect.origin.x + (rect.size.x - text_w) * 0.5;
            paint_label(cx, rect, label, x, COMMAND_LABEL_SIZE, ink);
        } else {
            draw_icon(
                cx.backend,
                icon,
                icon_origin(rect, ICON_SIZE),
                ICON_SIZE,
                ink,
                1.4,
            );
        }
    }

    pub(super) fn paint_command_focus(&self, cx: &mut PaintCx<'_>, b: B, rect: Rect) {
        if self.chrome_motion.keyboard_focus == Some(ChromeControl::TopBar(b))
            || (b == B::OpenAssetCenter && self.asset_trigger_focused)
        {
            crate::workspace_accessibility::paint_focus(cx.backend, rect, 6.0, &self.theme);
        }
    }
}
