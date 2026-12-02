//! The account/peer stack and its separate live collaboration entry.

use super::*;
use crate::widgets::top_bar_commands::{
    ACCOUNT_AVATAR, ACCOUNT_CHEVRON, ACCOUNT_GAP, ACCOUNT_STEP, COMMAND_LABEL_SIZE,
};

impl TopBar {
    pub(super) fn paint_desktop_account(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let button = B::OpenAccount;
        let ink = self.button_ink(cx, rect, button);
        let (count, badge) = self.desktop_account_stack(rect.size.x);
        let extra = count.saturating_sub(1) as f32 * ACCOUNT_STEP + badge;
        let tail = ACCOUNT_GAP + ACCOUNT_CHEVRON;
        let avatar_size = (rect.size.x - extra - tail - 2.0).clamp(0.0, ACCOUNT_AVATAR);
        let start = rect.origin.x + (rect.size.x - avatar_size - extra - tail) * 0.5;
        let cy = rect.origin.y + rect.size.y * 0.5;
        let avatar = Rect::xywh(start, cy - avatar_size * 0.5, avatar_size, avatar_size);
        cx.backend.save();
        cx.backend.clip_rect(rect);
        if count == 0 && self.account.is_signed_in() {
            paint_account_in_rect(cx, &self.theme, &self.account, avatar, false, false);
        } else if count == 0 {
            let size = ICON_SIZE.min(avatar_size);
            draw_icon(
                cx.backend,
                Icon::User,
                icon_origin(avatar, size),
                size,
                ink,
                1.4,
            );
        } else {
            let (surface, _) = capsule_colors(&self.theme);
            for (index, peer) in self.collab.avatars.iter().take(count).enumerate().rev() {
                let mut bounds = avatar;
                bounds.origin.x += index as f32 * ACCOUNT_STEP;
                cx.backend.fill_oval(
                    Rect {
                        origin: bounds.origin - Point2D::splat(1.0),
                        size: bounds.size + Point2D::splat(2.0),
                    },
                    surface,
                );
                crate::widgets::collab_avatar_paint::paint_collab_avatar(
                    cx,
                    peer,
                    bounds,
                    9.0,
                    cy + 3.0,
                );
            }
            if badge > 0.0 {
                let hidden = self.collab.avatars.len() + self.collab.participant_overflow - count;
                let label = format!("+{hidden}");
                let x = start + avatar_size + extra - badge + 3.0;
                paint_label(cx, rect, &label, x, 10.0, ink);
            }
        }
        draw_icon(
            cx.backend,
            if self.account_menu_open {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            },
            Point2D::new(
                start + avatar_size + extra + ACCOUNT_GAP,
                cy - ACCOUNT_CHEVRON * 0.5,
            ),
            ACCOUNT_CHEVRON,
            ink,
            1.4,
        );
        cx.backend.restore();
        self.paint_command_focus(cx, button, rect);
    }

    pub(super) fn paint_desktop_collaboration(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let button = B::OpenCollaboration;
        if let Some(label) = self.desktop_share_label {
            self.button_ink(cx, rect, button);
            self.paint_command_caption(cx, rect, label, Icon::Share, self.theme.foreground);
            self.paint_command_focus(cx, button, rect);
        } else {
            self.paint_action(cx, rect, button, Icon::Users);
        }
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
