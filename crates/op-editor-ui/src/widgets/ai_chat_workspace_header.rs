//! The professional editor's pinned conversation row and session disclosure.
//! Floating and touch chat keep their own header, sizing and controls.

use op_editor_core::{ChatHeaderButton, PinnedChatControl as Control};

use super::ai_chat_panel::AIChatPlaceholder;
use super::icons::{draw_icon, draw_spinning_loader, Icon};
use super::sidebar_navigation_chrome::SidebarColors;
use super::{AIChatHit, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout};

mod input;
pub(crate) use input::{activate, dismiss_on_press, extend, host_action, key};
pub use input::{is_control, EXPAND_ID, SESSIONS_ID};

pub(super) const HEIGHT: f32 = 48.0;
pub(super) const TITLE_FONT: f32 = 13.0;
const BUTTON: f32 = 28.0;
const BUTTON_RADIUS: f32 = 8.0;
const MENU_ROW: f32 = 28.0;
const MENU_PAD: f32 = 4.0;
const MAX_MENU_ROWS: usize = 8;

#[derive(Clone, Copy)]
struct Target {
    control: Control,
    rect: Rect,
}

struct Header {
    sessions: Target,
    expand: Target,
    divider: Rect,
}

impl Header {
    fn new(panel: &AIChatPlaceholder<'_>, rect: Rect) -> Option<Self> {
        if !panel.editor_column || rect.size.x < 76.0 || rect.size.y < HEIGHT {
            return None;
        }
        let x = rect.origin.x;
        let y = rect.origin.y + 7.5;
        let right = x + rect.size.x;
        let expand_x = right - 12.0 - BUTTON;
        let title_w = super::top_bar_geometry::estimated_text_width(title(panel), TITLE_FONT)
            + 30.0
            + if running(panel) { 14.0 } else { 0.0 };
        Some(Self {
            sessions: Target {
                control: Control::Sessions,
                rect: Rect::xywh(x + 12.0, y, title_w.min(expand_x - x - 20.0), BUTTON),
            },
            expand: Target {
                control: Control::Expand,
                rect: Rect::xywh(expand_x, y, BUTTON, BUTTON),
            },
            divider: Rect::xywh(x, rect.origin.y + HEIGHT - 1.0, rect.size.x, 1.0),
        })
    }

    fn targets(&self) -> [Target; 2] {
        [self.sessions, self.expand]
    }

    fn menu(&self, panel: &AIChatPlaceholder<'_>, rect: Rect) -> Option<SessionMenu> {
        if !panel.pinned_header.menu_open {
            return None;
        }
        let x = self.sessions.rect.origin.x;
        let y = self.divider.origin.y + 7.0;
        let width = (rect.size.x - 24.0).min(272.0);
        let rows =
            ((panel.composer_start_y(rect) - y - MENU_PAD * 2.0) / MENU_ROW).max(0.0) as usize;
        let rows = rows.min(MAX_MENU_ROWS);
        if rows == 0 {
            return None;
        }
        let count = panel.tabs_snapshot.len();
        let overflow = count >= rows && rows > 2;
        let page_size = if overflow { rows - 2 } else { rows - 1 };
        let page = if overflow {
            panel.pinned_header.menu_page.min((count - 1) / page_size)
        } else {
            0
        };
        let start = page * page_size;
        let end = (start + page_size).min(count);
        let row = |i: usize| {
            Rect::xywh(
                x + MENU_PAD,
                y + MENU_PAD + i as f32 * MENU_ROW,
                width - MENU_PAD * 2.0,
                MENU_ROW,
            )
        };
        let mut targets = vec![Target {
            control: Control::New,
            rect: row(0),
        }];
        for (i, index) in (start..end).enumerate() {
            let r = row(i + 1);
            let close_x = r.origin.x + r.size.x - MENU_ROW;
            targets.extend([
                Target {
                    control: Control::Switch(index),
                    rect: Rect::xywh(r.origin.x, r.origin.y, r.size.x - MENU_ROW, MENU_ROW),
                },
                Target {
                    control: Control::Close(index),
                    rect: Rect::xywh(close_x, r.origin.y, MENU_ROW, MENU_ROW),
                },
            ]);
        }
        let visible_rows = 1 + end - start + usize::from(overflow);
        if overflow {
            let r = row(visible_rows - 1);
            if page > 0 {
                targets.push(Target {
                    control: Control::Previous,
                    rect: Rect::xywh(r.origin.x, r.origin.y, MENU_ROW, MENU_ROW),
                });
            }
            if end < count {
                targets.push(Target {
                    control: Control::Next,
                    rect: Rect::xywh(
                        r.origin.x + r.size.x - MENU_ROW,
                        r.origin.y,
                        MENU_ROW,
                        MENU_ROW,
                    ),
                });
            }
        }
        Some(SessionMenu {
            rect: Rect::xywh(x, y, width, MENU_PAD * 2.0 + visible_rows as f32 * MENU_ROW),
            targets,
        })
    }
}

struct SessionMenu {
    rect: Rect,
    targets: Vec<Target>,
}

fn title<'a>(panel: &'a AIChatPlaceholder<'_>) -> &'a str {
    &panel.tabs_snapshot[panel.active_tab_index].title
}

fn running(panel: &AIChatPlaceholder<'_>) -> bool {
    panel.state.agents_running.0 > 0
}

fn contains(rect: Rect, point: Point2D) -> bool {
    let end = rect.origin + rect.size;
    rect.contains(point) && point.x < end.x && point.y < end.y
}

pub(super) fn hit(panel: &AIChatPlaceholder<'_>, rect: Rect, point: Point2D) -> Option<AIChatHit> {
    let header = Header::new(panel, rect)?;
    for target in header.targets() {
        if contains(target.rect, point) {
            return Some(AIChatHit::PinnedHeader(target.control));
        }
    }
    let menu = header.menu(panel, rect)?;
    if !contains(menu.rect, point) {
        return None;
    }
    Some(
        menu.targets
            .iter()
            .find(|target| contains(target.rect, point))
            .map_or(AIChatHit::Inside, |target| {
                AIChatHit::PinnedHeader(target.control)
            }),
    )
}

fn label(panel: &AIChatPlaceholder<'_>, key: &'static str) -> &'static str {
    op_i18n::translate(panel.locale, key)
}

fn is_hot(panel: &AIChatPlaceholder<'_>, control: Control) -> bool {
    panel.header_hover == Some(ChatHeaderButton::Pinned(control))
}

fn is_focused(panel: &AIChatPlaceholder<'_>, control: Control) -> bool {
    !panel.state.focused && panel.pinned_header.focus == Some(control)
}

fn inset(rect: Rect, pad: f32) -> Rect {
    Rect::xywh(
        rect.origin.x + pad,
        rect.origin.y + pad,
        (rect.size.x - pad * 2.0).max(0.0),
        (rect.size.y - pad * 2.0).max(0.0),
    )
}

fn feedback(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, target: Target) {
    super::button::paint_button_feedback_wash(
        cx.backend,
        &panel.theme,
        target.rect,
        BUTTON_RADIUS,
        is_hot(panel, target.control),
        panel.header_pressed == Some(ChatHeaderButton::Pinned(target.control)),
    );
    if is_focused(panel, target.control) {
        cx.backend.stroke_round_rect(
            inset(target.rect, 0.75),
            BUTTON_RADIUS - 0.75,
            panel.theme.ring,
            1.5,
        );
    }
}

fn text(cx: &mut PaintCx<'_>, r: Rect, content: &str, color: Color, size: f32, weight: u16) -> f32 {
    if r.size.x <= 0.0 {
        return 0.0;
    }
    let value = crate::util::ellipsize_to_width(content, r.size.x, |s| {
        super::text_metrics::measure_chrome_weighted(cx.backend, s, size, weight)
    });
    let width = super::text_metrics::measure_chrome_weighted(cx.backend, &value, size, weight);
    cx.backend.draw_text(
        &TextLayout::single_run(&value, "system-ui", size, color.to_jian(), Point2D::ZERO)
            .with_font_weight(weight),
        Point2D::new(r.origin.x, jian_widgets::centered_text_baseline_y(r, size)),
    );
    width
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, rect: Rect) {
    let Some(header) = Header::new(panel, rect) else {
        return;
    };
    let colors = SidebarColors::new(&panel.theme);
    let (edge, divider) = if panel.theme.background.r < 0.5 {
        (Color::rgb_u8(63, 63, 71), Color::rgb_u8(51, 51, 57))
    } else {
        (colors.edge, colors.divider)
    };
    cx.backend.fill_rect(header.divider, divider);
    feedback(panel, cx, header.sessions);
    let title_rect = header.sessions.rect;
    let x = title_rect.origin.x + 4.0;
    let y = title_rect.origin.y;
    let title_w = title_rect.size.x - 24.0 - if running(panel) { 14.0 } else { 0.0 };
    let ink = text(
        cx,
        Rect::xywh(x, y, title_w, BUTTON),
        title(panel),
        colors.ink,
        TITLE_FONT,
        450,
    );
    if running(panel) {
        draw_spinning_loader(
            cx.backend,
            Point2D::new(x + ink + 4.0, y + 9.0),
            10.0,
            colors.muted_ink,
            1.4,
            panel.now_ms,
        );
    }
    if panel.pinned_header.menu_open
        || is_hot(panel, Control::Sessions)
        || is_focused(panel, Control::Sessions)
    {
        draw_icon(
            cx.backend,
            Icon::ChevronDown,
            title_rect.origin + Point2D::new(title_rect.size.x - 17.0, 8.0),
            12.0,
            colors.muted_ink,
            1.4,
        );
    }

    let expand = header.expand.rect;
    feedback(panel, cx, header.expand);
    if !is_focused(panel, Control::Expand) {
        cx.backend
            .stroke_round_rect(inset(expand, 0.5), BUTTON_RADIUS - 0.5, edge, 1.0);
    }
    let arrow = if panel.pinned_header.expanded {
        "M5 19l5-5M5 14h5v5M19 5l-5 5M14 5v5h5"
    } else {
        "M5 19L19 5M14 5h5v5M5 14v5h5"
    };
    cx.backend.stroke_svg_path(
        arrow,
        expand.origin + Point2D::splat(5.0),
        18.0,
        colors.muted_ink,
        1.4,
    );
}

pub(super) fn paint_overlay(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, rect: Rect) {
    let Some(header) = Header::new(panel, rect) else {
        return;
    };
    if let Some(menu) = header.menu(panel, rect) {
        let theme = &panel.theme;
        cx.backend
            .fill_round_rect(menu.rect, BUTTON_RADIUS, theme.popover);
        cx.backend.stroke_round_rect(
            inset(menu.rect, 0.5),
            BUTTON_RADIUS - 0.5,
            theme.border,
            1.0,
        );
        for target in menu.targets {
            feedback(panel, cx, target);
            let r = target.rect;
            let icon = match target.control {
                Control::New => {
                    text(
                        cx,
                        Rect::xywh(r.origin.x + 30.0, r.origin.y, r.size.x - 38.0, r.size.y),
                        label(panel, "ai.newChat"),
                        theme.foreground,
                        12.0,
                        500,
                    );
                    Some(Icon::Plus)
                }
                Control::Switch(i) => {
                    let active = i == panel.active_tab_index;
                    text(
                        cx,
                        Rect::xywh(r.origin.x + 30.0, r.origin.y, r.size.x - 34.0, r.size.y),
                        &panel.tabs_snapshot[i].title,
                        theme.foreground,
                        12.0,
                        if active { 500 } else { 400 },
                    );
                    active.then_some(Icon::Check)
                }
                Control::Close(_) => Some(Icon::Close),
                Control::Previous => Some(Icon::ChevronLeft),
                Control::Next => Some(Icon::ChevronRight),
                _ => None,
            };
            if let Some(icon) = icon {
                draw_icon(
                    cx.backend,
                    icon,
                    r.origin + Point2D::splat(7.0),
                    14.0,
                    theme.muted_foreground,
                    1.4,
                );
            }
        }
    } else if is_hot(panel, Control::Expand) {
        super::tooltip::paint_tooltip(
            cx,
            &panel.theme,
            header.expand.rect,
            label(panel, expansion_key(panel)),
            None,
            super::tooltip::TooltipPlacement::Below,
            Some((rect.origin.x + 4.0, rect.origin.x + rect.size.x - 4.0)),
        );
    }
}

fn expansion_key(panel: &AIChatPlaceholder<'_>) -> &'static str {
    if panel.pinned_header.expanded {
        "ai.restore"
    } else {
        "ai.maximize"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::EditorState;

    #[test]
    fn session_disclosure_keeps_older_and_overflow_tabs_reachable() {
        let mut state = EditorState::new();
        state.editor_ui.enter_chat_tab();
        for _ in 0..10 {
            state.chat.new_tab();
        }
        state.editor_ui.pinned_chat_header.menu_open = true;
        let rect = Rect::xywh(8.0, 99.0, 378.0, 500.0);
        let panel = AIChatPlaceholder::from_editor(&state);
        let menu = Header::new(&panel, rect)
            .unwrap()
            .menu(&panel, rect)
            .unwrap();
        assert!(menu
            .targets
            .iter()
            .any(|target| target.control == Control::Next));
        for index in [Control::Switch(0), Control::Close(0)] {
            let target = menu
                .targets
                .iter()
                .find(|target| target.control == index)
                .unwrap();
            let center = target.rect.origin + target.rect.size / 2.0;
            assert_eq!(
                hit(&panel, rect, center),
                Some(AIChatHit::PinnedHeader(index))
            );
        }
        state.editor_ui.pinned_chat_header.menu_page = 1;
        let panel = AIChatPlaceholder::from_editor(&state);
        let menu = Header::new(&panel, rect)
            .unwrap()
            .menu(&panel, rect)
            .unwrap();
        assert!(menu
            .targets
            .iter()
            .any(|target| target.control == Control::Previous));
        assert!(menu
            .targets
            .iter()
            .any(|target| target.control == Control::Switch(10)));
        assert!(menu.rect.origin.y + menu.rect.size.y <= panel.composer_start_y(rect));
    }
}
