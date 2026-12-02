//! The professional editor's pinned conversation row and session disclosure.
//! Floating and touch chat keep their own header, sizing and controls.

use op_editor_core::{ChatHeaderButton, PinnedChatControl as Control};

use super::ai_chat_panel::AIChatPlaceholder;
use super::icons::{draw_icon, draw_spinning_loader, Icon};
use super::sidebar_navigation_chrome::SidebarColors;
use super::{AIChatHit, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout};

mod history;
mod input;
pub(crate) use history::scroll;
pub(crate) use input::{activate, dismiss_on_press, extend, host_action, key};
pub use input::{is_control, EXPAND_ID, SESSIONS_ID};

pub(super) const HEIGHT: f32 = 48.0;
pub(super) const TITLE_FONT: f32 = 13.0;
const BUTTON: f32 = 28.0;
const BUTTON_RADIUS: f32 = 8.0;

#[derive(Clone, Copy)]
struct Target {
    control: Control,
    rect: Rect,
}

struct Header {
    sessions: Target,
    expand: Target,
    new: Option<Target>,
    divider: Rect,
}

fn expanded_history_rail(chat: Rect) -> Rect {
    let width = (chat.origin.x - 16.0).clamp(0.0, 330.0);
    let top = 101.0;
    Rect::xywh(
        8.0,
        top,
        width,
        (chat.origin.y + chat.size.y - top).max(0.0),
    )
}

fn back_to_canvas_rect() -> Rect {
    Rect::xywh(20.0, 56.0, 125.0, 36.0)
}

impl Header {
    fn new(panel: &AIChatPlaceholder<'_>, rect: Rect) -> Option<Self> {
        if !panel.editor_column || rect.size.x < 76.0 || rect.size.y < HEIGHT {
            return None;
        }
        if panel.pinned_header.expanded {
            let rail = expanded_history_rail(rect);
            let header_y = rail.origin.y + 7.0;
            let right = rail.origin.x + rail.size.x;
            let new =
                (rail.size.x >= super::editor_workspace::EXPANDED_HISTORY_MIN).then(|| Target {
                    control: Control::New,
                    rect: Rect::xywh(right - 74.0, header_y, BUTTON, BUTTON),
                });
            let sessions_w =
                (new.map_or(right - 38.0, |target| target.rect.origin.x) - 24.0).max(0.0);
            return Some(Self {
                sessions: Target {
                    control: Control::Sessions,
                    rect: Rect::xywh(20.0, header_y, sessions_w, BUTTON),
                },
                expand: Target {
                    control: Control::Expand,
                    rect: Rect::xywh(right - 38.0, header_y, BUTTON, BUTTON),
                },
                new,
                divider: Rect::xywh(
                    rail.origin.x,
                    rail.origin.y + HEIGHT - 1.0,
                    rail.size.x,
                    1.0,
                ),
            });
        }
        let x = rect.origin.x;
        let y = rect.origin.y + 7.5;
        let right = x + rect.size.x;
        let expand_x = right - 12.0 - BUTTON;
        let new = (panel.pinned_header.menu_open && rect.size.x >= 120.0).then(|| Target {
            control: Control::New,
            rect: Rect::xywh(expand_x - BUTTON - 4.0, y, BUTTON, BUTTON),
        });
        let title_end = new.map_or(expand_x, |new| new.rect.origin.x);
        let title_w =
            super::top_bar_geometry::estimated_text_width(header_title(panel), TITLE_FONT)
                + 30.0
                + if running(panel) { 14.0 } else { 0.0 };
        Some(Self {
            sessions: Target {
                control: Control::Sessions,
                rect: Rect::xywh(
                    x + 12.0,
                    y,
                    title_w.min((title_end - x - 20.0).max(0.0)),
                    BUTTON,
                ),
            },
            expand: Target {
                control: Control::Expand,
                rect: Rect::xywh(expand_x, y, BUTTON, BUTTON),
            },
            new,
            divider: Rect::xywh(x, rect.origin.y + HEIGHT - 1.0, rect.size.x, 1.0),
        })
    }

    fn targets(self) -> impl Iterator<Item = Target> {
        [Some(self.sessions), self.new, Some(self.expand)]
            .into_iter()
            .flatten()
    }
}

fn title<'a>(panel: &'a AIChatPlaceholder<'_>) -> &'a str {
    &panel.tabs_snapshot[panel.active_tab_index].title
}

fn header_title<'a>(panel: &'a AIChatPlaceholder<'_>) -> &'a str {
    if panel.pinned_header.menu_open || panel.pinned_header.expanded {
        label(panel, "ai.chatHistory")
    } else {
        title(panel)
    }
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
    if panel.pinned_header.expanded && back_to_canvas_rect().contains(point) {
        return Some(AIChatHit::PinnedHeader(Control::Expand));
    }
    for target in header.targets() {
        if contains(target.rect, point) {
            return Some(AIChatHit::PinnedHeader(target.control));
        }
    }
    let history = history::History::new(panel, rect)?;
    if !contains(history.rect, point) {
        return None;
    }
    let target = history
        .visible_targets()
        .find(|target| contains(target.rect, point));
    Some(target.map_or(AIChatHit::Inside, |target| {
        AIChatHit::PinnedHeader(target.control)
    }))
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
    if panel.pinned_header.expanded {
        let back = back_to_canvas_rect();
        draw_icon(
            cx.backend,
            Icon::ArrowLeft,
            back.origin + Point2D::new(6.0, 11.0),
            14.0,
            colors.muted_ink,
            1.5,
        );
        let back_label = if panel.locale == op_editor_core::Locale::ZhCn {
            "返回画布"
        } else {
            "Back to canvas"
        };
        text(
            cx,
            Rect::xywh(
                back.origin.x + 26.0,
                back.origin.y,
                back.size.x - 26.0,
                back.size.y,
            ),
            back_label,
            colors.muted_ink,
            13.0,
            500,
        );
    }
    cx.backend.fill_rect(header.divider, divider);
    feedback(panel, cx, header.sessions);
    let title_rect = header.sessions.rect;
    let x = title_rect.origin.x + 4.0;
    let y = title_rect.origin.y;
    let title_w = title_rect.size.x - 24.0 - if running(panel) { 14.0 } else { 0.0 };
    let ink = text(
        cx,
        Rect::xywh(x, y, title_w, BUTTON),
        header_title(panel),
        colors.ink,
        TITLE_FONT,
        450,
    );
    if running(panel) && !panel.pinned_header.menu_open {
        draw_spinning_loader(
            cx.backend,
            Point2D::new(x + ink + 4.0, y + 9.0),
            10.0,
            colors.muted_ink,
            1.4,
            panel.now_ms,
        );
    }
    if is_hot(panel, Control::Sessions) || is_focused(panel, Control::Sessions) {
        draw_icon(
            cx.backend,
            Icon::ChevronDown,
            title_rect.origin + Point2D::new(title_rect.size.x - 17.0, 8.0),
            12.0,
            colors.muted_ink,
            1.4,
        );
    }

    if let Some(new) = header.new {
        history::paint_control(panel, cx, new, Icon::Plus, colors.ink);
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

pub(super) fn paint_history(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    rect: Rect,
) -> bool {
    let Some(history) = history::History::new(panel, rect) else {
        return false;
    };
    history.paint(panel, cx);
    !panel.pinned_header.expanded
}

pub(super) fn paint_overlay(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, rect: Rect) {
    let Some(header) = Header::new(panel, rect) else {
        return;
    };
    if is_hot(panel, Control::Expand) {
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
    fn chat_history_scroll_exposes_older_rows_without_scrolling_the_transcript() {
        let mut state = EditorState::new();
        state.editor_ui.enter_chat_tab();
        for _ in 0..20 {
            state.chat.new_tab();
        }
        state.editor_ui.pinned_chat_header.menu_open = true;
        let rect = Rect::xywh(8.0, 99.0, 378.0, 500.0);
        let panel = AIChatPlaceholder::from_editor(&state);
        let menu = history::History::new(&panel, rect).unwrap();
        assert!(menu
            .targets
            .iter()
            .any(|target| target.control == Control::Next));
        for index in [Control::Switch(20), Control::Close(20)] {
            let target = menu
                .visible_targets()
                .find(|target| target.control == index)
                .unwrap();
            let center = target.rect.origin + target.rect.size / 2.0;
            assert_eq!(
                hit(&panel, rect, center),
                Some(AIChatHit::PinnedHeader(index))
            );
        }
        let point = menu.rect.origin + Point2D::new(20.0, 25.0);
        assert_eq!(scroll(&mut state, rect, point, -1000.0), Some(true));
        assert_eq!(state.chat.transcript_scroll.offset, 0.0);
        assert_eq!(scroll(&mut state, rect, point, -40.0), Some(false));
        let panel = AIChatPlaceholder::from_editor(&state);
        let menu = history::History::new(&panel, rect).unwrap();
        assert!(menu
            .targets
            .iter()
            .any(|target| target.control == Control::Previous));
        assert!(menu
            .targets
            .iter()
            .any(|target| target.control == Control::Switch(0)));
        assert!(menu.rect.origin.y + menu.rect.size.y <= panel.composer_start_y(rect));
    }

    #[test]
    fn chat_history_is_independent_of_comments_and_returns_to_existing_drafts() {
        let mut state = EditorState::new();
        state.editor_ui.comments.mode = true;
        state.chat.set_input_text("preserve this draft");
        let camera = state.viewport;
        let file = state.doc.clone();
        let instance = state.chat.instance_id();
        assert!(super::super::slides_panel_flow::select_chat_history(
            &mut state, 20
        ));
        assert!(state.editor_ui.pinned_chat_header.menu_open);
        assert!(!state.chat.focused);
        activate(&mut state, Control::New, 21);
        assert!(!state.editor_ui.pinned_chat_header.menu_open);
        assert_eq!(state.chat.tab_count(), 2);
        assert!(state.chat.input.text().is_empty());
        assert!(super::super::slides_panel_flow::select_chat_history(
            &mut state, 22
        ));
        activate(&mut state, Control::Switch(0), 23);
        assert_eq!(state.chat.instance_id(), instance);
        assert_eq!(state.chat.input.text(), "preserve this draft");
        assert!(state.editor_ui.comments.mode);
        assert!(!state.editor_ui.pinned_chat_header.menu_open);
        assert_eq!(state.viewport, camera);
        assert_eq!(state.doc, file);
    }
}
