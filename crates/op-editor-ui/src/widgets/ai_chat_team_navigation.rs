//! Keep the latest real team reachable while the transcript follows newer output.

use std::hash::{DefaultHasher, Hash, Hasher};

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{EditorState, Locale};

use super::ai_chat_panel::{AIChatPlaceholder, PAD};
use super::ai_chat_panel_controls::draw_label;
use super::ai_chat_panel_footer::fit_footer_label;
use super::ai_chat_team_conversation::{is_option, Selector, TRIGGER};
use super::ai_chat_team_records::{MemberRow, ResultLink};
use super::ai_chat_transcript::effective_offset_of;
use super::ai_chat_transcript_cache::{cached_canonical_transcript_owned, CanonicalTranscript};
use super::chat_click_flow::{apply_chat_hit, ChatClickStep};
use super::editor_navigation_host::NavigationHost;
use super::icons::{draw_icon, Icon};
use super::{AIChatHit, PaintCx};
use crate::{Point2D, Rect};

const SHORTCUT_H: f32 = 26.0;
const SHORTCUT_INSET: f32 = SHORTCUT_H + 7.0;
// Reserved separately from the Layer, Slides and menu controls and still an
// exact JavaScript integer. Record and Stop are adjacent for focus recovery.
const NAMESPACE: u64 = 0x000B_0000_0000_0000;
pub const JUMP_ID: u64 = NAMESPACE;
const OPEN_INLINE: u64 = 1 << 47;
const RESULT_INLINE: u64 = 1 << 46;
const CONTROL_HASH: u64 = 0x0000_3FFF_FFFF_FFFC;

pub fn is_control(id: u64) -> bool {
    id >> 48 == NAMESPACE >> 48
}

pub fn is_stop(id: u64) -> bool {
    is_control(id) && id & 1 == 1
}

impl AIChatPlaceholder<'_> {
    pub fn body_rect(&self, rect: Rect) -> Rect {
        self.transcript_rects(rect).0
    }

    pub(crate) fn transcript_rects(&self, rect: Rect) -> (Rect, Option<Rect>) {
        let top = rect.origin.y + self.header_height() + 14.0;
        let bottom = self.composer_start_y(rect) - PAD - 8.0;
        let mut body = Rect::xywh(
            rect.origin.x + PAD,
            top,
            rect.size.x - PAD * 2.0,
            (bottom - top).max(0.0),
        );
        if self.composer_only
            || self.is_minimized_panel()
            || body.size.x < 120.0
            || body.size.y < SHORTCUT_INSET + 64.0
            || !self
                .state
                .messages
                .iter()
                .rev()
                .any(|message| !message.team_members.is_empty())
        {
            return (body, None);
        }
        let shortcut = Rect::xywh(body.origin.x, top, body.size.x, SHORTCUT_H);
        body.origin.y += SHORTCUT_INSET;
        body.size.y -= SHORTCUT_INSET;
        (body, Some(shortcut))
    }
}

fn jump_hit(canonical: &CanonicalTranscript, body: Rect) -> Option<AIChatHit> {
    let team = canonical
        .items
        .iter()
        .rev()
        .find_map(|item| item.team.as_ref())?;
    let max = (canonical.total_height - body.size.y).max(0.0);
    // Round down so a fractionally positioned roster heading is not clipped.
    Some(AIChatHit::JumpToTeam(
        (team.origin.y - body.origin.y).clamp(0.0, max).floor() as u32,
    ))
}

pub(super) fn pointer_hit(
    panel: &AIChatPlaceholder<'_>,
    canonical: &CanonicalTranscript,
    body: Rect,
    bar: Rect,
    point: Point2D,
) -> Option<AIChatHit> {
    let selector = Selector::layout(panel.state, body, bar);
    if let Some(hit) = selector.and_then(|selector| selector.pointer_hit(panel.state, point)) {
        return Some(hit);
    }
    let jump = selector.map_or(bar, |selector| selector.jump);
    if jump.contains(point) {
        jump_hit(canonical, body)
    } else if bar.contains(point) {
        Some(AIChatHit::Inside)
    } else {
        None
    }
}

fn jump_label(locale: Locale) -> &'static str {
    op_i18n::translate(locale, "ai.team.jumpToLatest")
}

fn row_id(instance: u64, row: &MemberRow) -> u64 {
    let mut hash = DefaultHasher::new();
    instance.hash(&mut hash);
    row.id.hash(&mut hash);
    NAMESPACE | (hash.finish() & CONTROL_HASH) | 2
}

fn visible_rect(rect: Rect, body: Rect, scroll: f32) -> Option<Rect> {
    let origin = rect.origin - Point2D::new(0.0, scroll);
    let start = origin.max(body.origin);
    let end = (origin + rect.size).min(body.origin + body.size);
    (end.x > start.x && end.y > start.y).then_some(Rect {
        origin: start,
        size: end - start,
    })
}

struct MemberControl<'a> {
    id: u64,
    rect: Rect,
    message: usize,
    row: &'a MemberRow,
    result: Option<&'a ResultLink>,
}

impl MemberControl<'_> {
    fn hit(&self) -> AIChatHit {
        if let Some(result) = self.result {
            AIChatHit::RevealTeamResult(self.message, self.row.id.clone(), result.index)
        } else if is_stop(self.id) {
            AIChatHit::StopMember(self.row.id.clone())
        } else if self.id & OPEN_INLINE != 0 {
            AIChatHit::ChooseTeamConversation(Some(self.row.id.clone()))
        } else {
            AIChatHit::ToggleMemberRecord(self.message, self.row.id.clone())
        }
    }

    fn node(&self, locale: Locale) -> Node {
        if let Some(result) = self.result {
            let mut link = button(self.row.details[result.lines.clone()].join(" "), self.rect);
            link.set_role(Role::Link);
            return link;
        }
        if is_stop(self.id) {
            let stop = op_i18n::translate(locale, "ai.team.stop");
            return button(format!("{stop} · {}", self.row.name), self.rect);
        }
        if self.id & OPEN_INLINE != 0 {
            let label = op_i18n::translate(locale, "ai.team.openConversation");
            return button(format!("{label} · {}", self.row.name), self.rect);
        }
        let row = self.row;
        let mut node = button(
            format!("{} · {} · {}", row.name, row.status, row.caption),
            self.rect,
        );
        node.set_expanded(row.open);
        if row.open {
            node.set_description(row.details.join(" "));
        }
        node
    }
}

fn member_controls<'a>(
    canonical: &'a CanonicalTranscript,
    body: Rect,
    scroll: f32,
    chat: &op_editor_core::ChatState,
) -> Vec<MemberControl<'a>> {
    let mut result = Vec::new();
    if chat.team_conversation_menu_open {
        return result;
    }
    let instance = chat.instance_id();
    for item in &canonical.items {
        let Some(team) = &item.team else { continue };
        for row in &team.rows {
            let id = row_id(instance, row);
            if let Some(mut label) = visible_rect(row.header, body, scroll) {
                if let Some(stop) = row.stop {
                    label.size.x = label.size.x.min(stop.origin.x - label.origin.x);
                }
                if label.size.x > 0.0 {
                    result.push(MemberControl {
                        id,
                        rect: label,
                        message: item.msg_index,
                        row,
                        result: None,
                    });
                }
            }
            if chat.team_stop_available {
                if let Some(rect) = row.stop.and_then(|stop| visible_rect(stop, body, scroll)) {
                    result.push(MemberControl {
                        id: id | 1,
                        rect,
                        message: item.msg_index,
                        row,
                        result: None,
                    });
                }
            }
            if let Some(rect) = row
                .conversation
                .and_then(|rect| visible_rect(rect, body, scroll))
            {
                result.push(MemberControl {
                    id: id | OPEN_INLINE,
                    rect,
                    message: item.msg_index,
                    row,
                    result: None,
                });
            }
            for link in &row.results {
                if let Some(rect) = visible_rect(link.rect, body, scroll) {
                    let mut hash = DefaultHasher::new();
                    id.hash(&mut hash);
                    link.index.hash(&mut hash);
                    result.push(MemberControl {
                        id: NAMESPACE | RESULT_INLINE | (hash.finish() & CONTROL_HASH) | 2,
                        rect,
                        message: item.msg_index,
                        row,
                        result: Some(link),
                    });
                }
            }
        }
    }
    result
}

fn resolved_focus(
    requested: u64,
    controls: &[MemberControl<'_>],
    selector: Option<Selector>,
    chat: &op_editor_core::ChatState,
) -> u64 {
    if requested == JUMP_ID
        || selector.is_some_and(|selector| selector.focus_rect(chat, requested).is_some())
    {
        return requested;
    }
    if controls.iter().any(|control| control.id == requested) {
        requested
    } else if is_stop(requested)
        && controls
            .iter()
            .any(|control| control.id == (requested & !1))
    {
        // Stop leaves the record in place. Once Stop is hidden, return to
        // that same member, never to a sibling's Stop control.
        requested & !1
    } else if selector.is_some()
        && (chat.selected_team_member().is_some() || chat.team_conversation_menu_open)
    {
        TRIGGER
    } else {
        JUMP_ID
    }
}

pub(super) fn paint(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    body: Rect,
    shortcut: Rect,
    canonical: &CanonicalTranscript,
    scroll: f32,
) {
    let theme = &panel.theme;
    let selector = Selector::layout(panel.state, body, shortcut);
    let shortcut = selector.map_or(shortcut, |selector| selector.jump);
    let (x, y) = (shortcut.origin.x, shortcut.origin.y);
    cx.backend
        .fill_round_rect(shortcut, 7.0, theme.muted.with_alpha(0.55));
    cx.backend
        .stroke_round_rect(shortcut, 7.0, theme.border, 1.0);
    if selector.is_none() {
        draw_icon(
            cx.backend,
            Icon::Users,
            Point2D::new(x + 8.0, y + 6.0),
            14.0,
            theme.muted_foreground,
            1.35,
        );
    }
    draw_icon(
        cx.backend,
        Icon::ArrowRight,
        Point2D::new(x + shortcut.size.x - 22.0, y + 6.0),
        14.0,
        theme.muted_foreground,
        1.35,
    );
    let inset = if selector.is_some() { 8.0 } else { 28.0 };
    let label = fit_footer_label(
        cx.backend,
        jump_label(panel.locale),
        11.0,
        shortcut.size.x - inset - 27.0,
    );
    draw_label(cx, &label, 11.0, theme.foreground, x + inset, y + 17.0);
    if let Some(selector) = selector {
        selector.paint(cx, theme, panel.state, panel.locale);
    }

    if let Some(id) = panel
        .state
        .team_keyboard_focus
        .filter(|_| !panel.state.focused)
    {
        let controls = member_controls(canonical, body, scroll, panel.state);
        let id = resolved_focus(id, &controls, selector, panel.state);
        let rect = selector
            .and_then(|selector| selector.focus_rect(panel.state, id))
            .unwrap_or_else(|| {
                controls
                    .iter()
                    .find(|control| control.id == id)
                    .map_or(shortcut, |control| control.rect)
            });
        cx.backend.stroke_round_rect(rect, 7.0, theme.ring, 1.5);
    }
}

fn available(state: &EditorState, now: u64) -> bool {
    let ui = &state.editor_ui;
    !super::editor_menus::higher_surface(state, now)
        && !super::editor_menus::layer_open(state)
        && !super::editor_menus::shape_open(state)
        && !ui.prompt_center.open
        && !ui.chat_model_picker.open
        && !ui.parallel_agents_picker_open
}

pub(super) fn button(label: impl Into<String>, rect: Rect) -> Node {
    let mut node = Node::new(Role::Button);
    node.set_label(label.into());
    node.add_action(Action::Focus);
    node.add_action(Action::Click);
    node.set_bounds(accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    ));
    node
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    panel: &AIChatPlaceholder<'_>,
    state: &EditorState,
    rect: Rect,
) {
    if !available(state, panel.now_ms) {
        return;
    }
    let (body, Some(shortcut)) = panel.transcript_rects(rect) else {
        return;
    };
    let messages = panel.state.transcript_messages();
    let canonical = cached_canonical_transcript_owned(panel.owner, messages, body, panel.locale);
    let scroll = effective_offset_of(
        &canonical,
        body,
        panel.state.transcript_scroll.offset,
        panel.state.transcript_pinned,
    );
    let controls = member_controls(&canonical, body, scroll, panel.state);
    let mut nodes = Vec::with_capacity(controls.len() + 1);
    let selector = Selector::layout(panel.state, body, shortcut);
    if let Some(selector) = selector {
        selector.extend(&mut nodes, panel.state, panel.locale);
    }
    let jump = selector.map_or(shortcut, |selector| selector.jump);
    nodes.push((NodeId(JUMP_ID), button(jump_label(panel.locale), jump)));
    if panel.state.selected_team_member().is_some() && !panel.state.team_conversation_menu_open {
        for (index, message) in messages
            .iter()
            .enumerate()
            .filter(|(_, message)| !message.content.is_empty())
        {
            let mut node = Node::new(Role::Label);
            node.set_label(message.content.clone());
            nodes.push((NodeId(JUMP_ID | 0x40 | (index as u64 * 4)), node));
        }
    }
    nodes.extend(
        controls
            .iter()
            .map(|control| (NodeId(control.id), control.node(panel.locale))),
    );
    if let Some((_, chat)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        chat.set_children(
            nodes
                .iter()
                .filter_map(|(id, _)| (!is_option(id.0)).then_some(*id))
                .collect::<Vec<_>>(),
        );
        tree.nodes.extend(nodes);
        if let Some(id) = panel
            .state
            .team_keyboard_focus
            .filter(|_| !panel.state.focused)
        {
            tree.focus = NodeId(resolved_focus(id, &controls, selector, panel.state));
        }
    }
}

fn apply_a11y<H: NavigationHost + ?Sized>(
    host: &mut H,
    rect: Rect,
    owner: u64,
    id: u64,
    focus: bool,
    now: u64,
) -> bool {
    let state = host.navigation_state();
    if !available(state, now) {
        return false;
    }
    let panel = AIChatPlaceholder::from_editor_at(state, now).owned_by(owner);
    let (body, Some(shortcut)) = panel.transcript_rects(rect) else {
        return false;
    };
    let canonical = cached_canonical_transcript_owned(
        owner,
        panel.state.transcript_messages(),
        body,
        panel.locale,
    );
    let offset = effective_offset_of(
        &canonical,
        body,
        panel.state.transcript_scroll.offset,
        panel.state.transcript_pinned,
    );
    let selector_hit = Selector::layout(panel.state, body, shortcut)
        .and_then(|selector| selector.accessible_hit(panel.state, id));
    let keep_offset = selector_hit.is_none() && id != JUMP_ID && id & OPEN_INLINE == 0;
    let hit = if id == JUMP_ID {
        jump_hit(&canonical, body)
    } else {
        selector_hit.or_else(|| {
            member_controls(&canonical, body, offset, panel.state)
                .iter()
                .find(|control| control.id == id)
                .map(MemberControl::hit)
        })
    };
    let Some(hit) = hit else { return false };
    state.chat.team_keyboard_focus = Some(id);
    state.chat.blur_input(now);
    state.editor_ui.editor_chrome_motion.keyboard_focus = None;
    if keep_offset {
        // Keep keyboard focus in view when streamed output extends the tail.
        state.chat.transcript_scroll.offset = offset;
        state.chat.transcript_pinned = false;
    }
    if !focus && id & RESULT_INLINE != 0 {
        return host.navigation_chat_hit(hit);
    }
    if !focus && apply_chat_hit(state, hit, now) == ChatClickStep::Dirty && is_stop(id) {
        // Stay on the record even if a rejected transport later offers Stop again.
        state.chat.team_keyboard_focus = Some(id & !1);
    }
    true
}

pub(super) fn menu_key<H: NavigationHost + ?Sized>(host: &mut H, key: &str) -> Option<bool> {
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    if !state.chat.team_conversation_menu_open || !available(state, now) {
        return None;
    }
    if key == "Tab" {
        state.chat.team_conversation_menu_open = false;
        host.navigation_invalidate();
        return None;
    }
    if super::ai_chat_team_conversation::key(&mut state.chat, key) {
        host.navigation_invalidate();
        Some(true)
    } else {
        None
    }
}

pub(super) fn dismiss_selector_on_press<H: NavigationHost + ?Sized>(
    host: &mut H,
    rect: Option<Rect>,
    point: Point2D,
    now: u64,
) {
    let state = host.navigation_state();
    if !state.chat.team_conversation_menu_open {
        return;
    }
    let panel = AIChatPlaceholder::from_editor_at(state, now);
    let inside_menu = rect
        .and_then(|rect| {
            let (body, bar) = panel.transcript_rects(rect);
            Selector::layout(panel.state, body, bar?)
        })
        .is_some_and(|selector| selector.contains(point));
    if !inside_menu {
        state.chat.team_conversation_menu_open = false;
        host.navigation_invalidate();
    }
}

pub fn clear_focus<H: NavigationHost + ?Sized>(host: &mut H) {
    if host
        .navigation_state()
        .chat
        .team_keyboard_focus
        .take()
        .is_some()
    {
        host.navigation_invalidate();
    }
}

pub fn host_action<H: NavigationHost + ?Sized>(
    host: &mut H,
    owner: u64,
    target: u64,
    focus: bool,
) -> Option<bool> {
    if !is_control(target) {
        if focus {
            clear_focus(host);
        }
        return None;
    }
    let (w, h, now) = host.navigation_metrics();
    let Some(rect) = host.navigation_composer(w, h) else {
        return Some(false);
    };
    let changed = apply_a11y(host, rect, owner, target, focus, now);
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}
