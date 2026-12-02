//! In-rail conversation history. The list is a separate surface from the
//! active transcript, so selecting or scrolling history cannot edit the draft.

use op_editor_core::{is_default_chat_title, EditorState};

use super::{
    contains, feedback, label, text, AIChatPlaceholder, Control, Icon, PaintCx, Target, HEIGHT,
};
use crate::{Point2D, Rect};

const ROW: f32 = 32.0;
const INSET: f32 = 8.0;
const PAD: f32 = 4.0;
pub(super) const PAGE_STEP: f32 = 192.0;

pub(super) struct History {
    pub rect: Rect,
    pub targets: Vec<Target>,
    list: Rect,
    count: usize,
    offset: f32,
    max: f32,
    list_targets: usize,
}

impl History {
    pub fn new(panel: &AIChatPlaceholder<'_>, chat: Rect) -> Option<Self> {
        if !panel.editor_column || !panel.pinned_header.menu_open {
            return None;
        }
        let rail = if panel.pinned_header.expanded {
            super::expanded_history_rail(chat)
        } else {
            Rect::xywh(
                chat.origin.x,
                chat.origin.y,
                chat.size.x,
                panel.composer_start_y(chat) - chat.origin.y,
            )
        };
        let rect = Rect::xywh(
            rail.origin.x,
            rail.origin.y + HEIGHT,
            rail.size.x,
            (rail.size.y - HEIGHT).max(0.0),
        );
        let count = history_count(panel);
        let mut list = Rect::xywh(
            rect.origin.x + INSET,
            rect.origin.y + PAD,
            (rect.size.x - INSET * 2.0).max(0.0),
            (rect.size.y - PAD * 2.0).max(0.0),
        );
        let height = count as f32 * ROW;
        let pages = height > list.size.y && list.size.y >= ROW * 2.0;
        if pages {
            list.size.y -= ROW;
        }
        let max = (height - list.size.y).max(0.0);
        let offset = panel.pinned_header.history_scroll.clamp(0.0, max);
        let mut history = Self {
            rect,
            list,
            count,
            offset,
            max,
            targets: Vec::new(),
            list_targets: 0,
        };
        if list.size.x <= ROW || list.size.y <= 0.0 {
            return Some(history);
        }
        let first = (offset / ROW).floor() as usize;
        let end = (((offset + list.size.y) / ROW).ceil() as usize).min(count);
        for i in first..end {
            let index = count - 1 - i;
            let y = list.origin.y + ROW * i as f32 - offset;
            let x = list.origin.x + list.size.x - ROW;
            history.targets.extend([
                Target {
                    control: Control::Switch(index),
                    rect: Rect::xywh(list.origin.x, y, list.size.x - ROW, ROW),
                },
                Target {
                    control: Control::Close(index),
                    rect: Rect::xywh(x, y, ROW, ROW),
                },
            ]);
        }
        history.list_targets = history.targets.len();
        if pages {
            let y = list.origin.y + list.size.y;
            let right = list.origin.x + list.size.x;
            if offset > 0.0 {
                history.targets.push(Target {
                    control: Control::Previous,
                    rect: Rect::xywh(right - ROW * 2.0, y, ROW, ROW),
                });
            }
            if offset < max {
                history.targets.push(Target {
                    control: Control::Next,
                    rect: Rect::xywh(right - ROW, y, ROW, ROW),
                });
            }
        }
        Some(history)
    }

    pub fn visible_targets(&self) -> impl Iterator<Item = Target> + '_ {
        self.targets
            .iter()
            .enumerate()
            .map(|(i, &target)| {
                if i >= self.list_targets {
                    return target;
                }
                let top = target.rect.origin.y.max(self.list.origin.y);
                let bottom = (target.rect.origin.y + target.rect.size.y)
                    .min(self.list.origin.y + self.list.size.y);
                Target {
                    rect: Rect::xywh(
                        target.rect.origin.x,
                        top,
                        target.rect.size.x,
                        (bottom - top).max(0.0),
                    ),
                    ..target
                }
            })
            .filter(|target| target.rect.size.y > 0.0)
    }

    pub fn paint(&self, panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>) {
        let colors = super::SidebarColors::new(&panel.theme);
        if self.count == 0 {
            text(
                cx,
                Rect::xywh(
                    self.list.origin.x + INSET,
                    self.list.origin.y,
                    (self.list.size.x - INSET * 2.0).max(0.0),
                    ROW,
                ),
                label(panel, "ai.chatHistory.empty"),
                colors.muted_ink,
                12.0,
                400,
            );
            return;
        }
        cx.backend.save();
        cx.backend.clip_rect(self.list);
        for target in &self.targets[..self.list_targets] {
            if let Control::Switch(i) = target.control {
                feedback(panel, cx, *target);
                let r = target.rect;
                let active = i == panel.active_tab_index;
                text(
                    cx,
                    Rect::xywh(
                        r.origin.x + INSET,
                        r.origin.y,
                        r.size.x - INSET * 2.0,
                        r.size.y,
                    ),
                    &panel.tabs_snapshot[i].title,
                    colors.ink,
                    13.0,
                    if active { 550 } else { 400 },
                );
            } else if let Control::Close(i) = target.control {
                if super::is_hot(panel, Control::Switch(i))
                    || super::is_hot(panel, target.control)
                    || super::is_focused(panel, target.control)
                {
                    paint_control(panel, cx, *target, Icon::Trash, colors.muted_ink);
                }
            }
        }
        if self.max > 0.0 && self.list.size.y >= ROW {
            let ratio = self.list.size.y / (self.list.size.y + self.max);
            let thumb = (ratio * self.list.size.y).max(14.0).min(self.list.size.y);
            let y = self.list.origin.y + self.offset / self.max * (self.list.size.y - thumb);
            cx.backend.fill_round_rect(
                Rect::xywh(self.list.origin.x + self.list.size.x - 2.0, y, 2.0, thumb),
                1.0,
                colors.muted_ink.with_alpha(0.35),
            );
        }
        cx.backend.restore();
        for target in &self.targets[self.list_targets..] {
            let icon = if target.control == Control::Previous {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            };
            paint_control(panel, cx, *target, icon, colors.muted_ink);
        }
    }
}

fn history_count(panel: &AIChatPlaceholder<'_>) -> usize {
    let count = panel.tabs_snapshot.len();
    let state = panel.state;
    if count == 1
        && is_default_chat_title(&state.title)
        && state.messages.is_empty()
        && state.input.effective_text().trim().is_empty()
        && state.pending_attachments.is_empty()
    {
        0
    } else {
        count
    }
}

pub(super) fn paint_control(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    target: Target,
    icon: Icon,
    color: crate::Color,
) {
    let rect = target.rect;
    feedback(panel, cx, target);
    super::draw_icon(
        cx.backend,
        icon,
        rect.origin + (rect.size - Point2D::splat(16.0)) / 2.0,
        16.0,
        color,
        1.4,
    );
}

pub(crate) fn scroll(
    state: &mut EditorState,
    chat: Rect,
    point: Point2D,
    delta: f32,
) -> Option<bool> {
    if !state.editor_ui.pinned_chat_header.menu_open {
        return None;
    }
    let panel = AIChatPlaceholder::from_editor(state);
    let history = History::new(&panel, chat)?;
    if !contains(history.rect, point) {
        return None;
    }
    if !delta.is_finite() {
        return Some(false);
    }
    let next = (history.offset - delta).clamp(0.0, history.max);
    let header = &mut state.editor_ui.pinned_chat_header;
    let changed = header.history_scroll != next;
    header.history_scroll = next;
    if changed {
        state.editor_ui.chat_header_hover = None;
    }
    Some(changed)
}
