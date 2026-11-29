//! The Agent Team selector shares its geometry across paint, hit and AX.

use accesskit::{HasPopup, Node, NodeId, Role, Toggled};
use op_editor_core::agent_team::{MemberRecord, TeamMemberId};
use op_editor_core::{ChatState, Locale};

use super::ai_chat_panel_controls::draw_label;
use super::ai_chat_panel_footer::fit_footer_label;
use super::ai_chat_team_navigation::button;
use super::icons::{draw_icon, Icon};
use super::{AIChatHit, PaintCx};
use crate::{Point2D, Rect, Theme};

pub(super) const TRIGGER: u64 = super::ai_chat_team_navigation::JUMP_ID | 4;
const MENU: u64 = super::ai_chat_team_navigation::JUMP_ID | 8;
const FIRST_OPTION: u64 = super::ai_chat_team_navigation::JUMP_ID | 0x100;

pub(super) fn is_option(id: u64) -> bool {
    id & !0xFF == FIRST_OPTION && id & 3 == 0
}

#[derive(Clone, Copy)]
pub(super) struct Selector {
    pub button: Rect,
    pub jump: Rect,
    menu: Option<(Rect, f32)>,
}

impl Selector {
    pub(super) fn layout(chat: &ChatState, body: Rect, bar: Rect) -> Option<Self> {
        let count = members(chat).count();
        if count == 0 {
            return None;
        }
        let width = bar.size.x * 0.56;
        let button = Rect::xywh(bar.origin.x, bar.origin.y, width, bar.size.y);
        let jump = Rect::xywh(
            bar.origin.x + width + 5.0,
            bar.origin.y,
            bar.size.x - width - 5.0,
            bar.size.y,
        );
        let menu = chat.team_conversation_menu_open.then(|| {
            let n = (count + 1) as f32;
            let row_h = ((body.size.y - 8.0) / n).min(28.0);
            let rect = Rect::xywh(
                body.origin.x,
                body.origin.y,
                body.size.x.min(260.0),
                8.0 + row_h * n,
            );
            (rect, row_h)
        });
        Some(Self { button, jump, menu })
    }

    pub(super) fn contains(&self, point: Point2D) -> bool {
        self.button.contains(point) || self.menu.is_some_and(|(rect, _)| rect.contains(point))
    }

    fn options<'a>(&self, chat: &'a ChatState) -> impl Iterator<Item = OptionRow<'a>> {
        self.menu.into_iter().flat_map(move |(rect, row_h)| {
            std::iter::once(None)
                .chain(members(chat).map(Some))
                .enumerate()
                .map(move |(i, member)| OptionRow {
                    id: option_id(i),
                    rect: Rect::xywh(
                        rect.origin.x + 4.0,
                        rect.origin.y + 4.0 + i as f32 * row_h,
                        rect.size.x - 8.0,
                        row_h,
                    ),
                    member,
                })
        })
    }

    pub(super) fn pointer_hit(&self, chat: &ChatState, point: Point2D) -> Option<AIChatHit> {
        if self.button.contains(point) {
            Some(AIChatHit::ToggleTeamConversationMenu)
        } else if let Some(row) = self.options(chat).find(|row| row.rect.contains(point)) {
            Some(row.hit())
        } else {
            self.menu
                .filter(|(rect, _)| rect.contains(point))
                .map(|_| AIChatHit::Inside)
        }
    }

    pub(super) fn accessible_hit(&self, chat: &ChatState, id: u64) -> Option<AIChatHit> {
        if id == TRIGGER {
            Some(AIChatHit::ToggleTeamConversationMenu)
        } else {
            self.options(chat)
                .find(|row| row.id == id)
                .map(|row| row.hit())
        }
    }

    pub(super) fn focus_rect(&self, chat: &ChatState, id: u64) -> Option<Rect> {
        if id == TRIGGER {
            Some(self.button)
        } else {
            self.options(chat)
                .find(|row| row.id == id)
                .map(|row| row.rect)
        }
    }

    pub(super) fn paint(
        &self,
        cx: &mut PaintCx<'_>,
        theme: &Theme,
        chat: &ChatState,
        locale: Locale,
    ) {
        let rect = self.button;
        cx.backend
            .fill_round_rect(rect, 7.0, theme.muted.with_alpha(0.55));
        cx.backend.stroke_round_rect(rect, 7.0, theme.border, 1.0);
        let text = fit_footer_label(
            cx.backend,
            selected_name(chat, locale),
            11.0,
            rect.size.x - 29.0,
        );
        draw_label(
            cx,
            &text,
            11.0,
            theme.foreground,
            rect.origin.x + 8.0,
            rect.origin.y + 17.0,
        );
        draw_icon(
            cx.backend,
            Icon::ChevronDown,
            Point2D::new(rect.origin.x + rect.size.x - 19.0, rect.origin.y + 7.0),
            12.0,
            theme.muted_foreground,
            1.3,
        );
        if let Some((popup, _)) = self.menu {
            cx.backend.fill_round_rect(popup, 7.0, theme.popover);
            cx.backend.stroke_round_rect(popup, 7.0, theme.border, 1.0);
            for row in self.options(chat) {
                if row.selected(chat) {
                    cx.backend.fill_round_rect(row.rect, 4.0, theme.accent);
                }
                let label = row.label(locale);
                let label = fit_footer_label(cx.backend, label, 11.0, row.rect.size.x - 16.0);
                let x = row.rect.origin.x + 8.0;
                let y = row.rect.origin.y + (row.rect.size.y * 0.5) + 4.0;
                draw_label(cx, &label, 11.0, theme.popover_foreground, x, y);
            }
        }
    }

    pub(super) fn extend(&self, nodes: &mut Vec<(NodeId, Node)>, chat: &ChatState, locale: Locale) {
        let label = op_i18n::translate(locale, "ai.team.conversations");
        let mut trigger = button(
            format!("{label} · {}", selected_name(chat, locale)),
            self.button,
        );
        trigger.set_has_popup(HasPopup::Menu);
        trigger.set_expanded(self.menu.is_some());
        if self.menu.is_some() {
            trigger.set_controls(vec![NodeId(MENU)]);
        }
        nodes.push((NodeId(TRIGGER), trigger));
        if self.menu.is_none() {
            return;
        }
        let first = nodes.len();
        for row in self.options(chat) {
            let mut item = button(row.label(locale), row.rect);
            item.set_role(Role::MenuItemRadio);
            item.set_toggled(if row.selected(chat) {
                Toggled::True
            } else {
                Toggled::False
            });
            if let Some(member) = row.member {
                item.set_description(member.assignment.label.clone());
            }
            nodes.push((NodeId(row.id), item));
        }
        let mut menu = Node::new(Role::Menu);
        menu.set_label(label);
        menu.set_children(nodes[first..].iter().map(|(id, _)| *id).collect::<Vec<_>>());
        nodes.push((NodeId(MENU), menu));
    }
}

fn members(chat: &ChatState) -> impl Iterator<Item = &MemberRecord> {
    chat.team_conversation_roster()
        .iter()
        .filter(|row| row.has_conversation())
}

fn selected_name(chat: &ChatState, locale: Locale) -> &str {
    chat.selected_team_member()
        .and_then(|id| members(chat).find(|member| &member.id == id))
        .map_or_else(
            || op_i18n::translate(locale, "ai.team.allAgents"),
            |member| member.assignment.name.as_str(),
        )
}

struct OptionRow<'a> {
    id: u64,
    rect: Rect,
    member: Option<&'a MemberRecord>,
}

impl OptionRow<'_> {
    fn id(&self) -> Option<&TeamMemberId> {
        self.member.map(|row| &row.id)
    }

    fn hit(&self) -> AIChatHit {
        AIChatHit::ChooseTeamConversation(self.id().cloned())
    }

    fn label(&self, locale: Locale) -> &str {
        self.member.map_or_else(
            || op_i18n::translate(locale, "ai.team.allAgents"),
            |member| member.assignment.name.as_str(),
        )
    }

    fn selected(&self, chat: &ChatState) -> bool {
        chat.selected_team_member() == self.id()
    }
}

fn option_id(index: usize) -> u64 {
    FIRST_OPTION + index as u64 * 4
}

pub(super) fn key(chat: &mut ChatState, key: &str) -> bool {
    if !chat.team_conversation_menu_open {
        return false;
    }
    let count = members(chat).count() + 1;
    let index = chat
        .team_keyboard_focus
        .and_then(|id| (0..count).find(|&i| option_id(i) == id));
    match key {
        "Escape" => chat.team_conversation_menu_open = false,
        "ArrowDown" | "ArrowUp" | "Home" | "End" => {
            let next = match key {
                "ArrowDown" => index.map_or(0, |i| (i + 1) % count),
                "ArrowUp" => index.map_or(count - 1, |i| (i + count - 1) % count),
                "End" => count - 1,
                _ => 0,
            };
            chat.team_keyboard_focus = Some(option_id(next));
            return true;
        }
        "Enter" | " " => {
            let member = index
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| members(chat).nth(i))
                .map(|member| member.id.clone());
            if index.is_some() {
                chat.select_team_conversation(member);
            } else {
                chat.team_conversation_menu_open = false;
            }
        }
        _ => return false,
    }
    chat.team_keyboard_focus = Some(TRIGGER);
    true
}
