//! Keep the latest real team reachable while the transcript follows newer output.

use std::hash::{DefaultHasher, Hash, Hasher};

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{EditorState, Locale};

use super::ai_chat_panel::{AIChatPlaceholder, HEADER_HEIGHT, PAD};
use super::ai_chat_panel_controls::draw_label;
use super::ai_chat_panel_footer::fit_footer_label;
use super::ai_chat_team_records::MemberRow;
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
        let top = rect.origin.y + HEADER_HEIGHT + 14.0;
        let bottom = self.composer_start_y(rect) - PAD - 8.0;
        let mut body = Rect::xywh(
            rect.origin.x + PAD,
            top,
            rect.size.x - PAD * 2.0,
            (bottom - top).max(0.0),
        );
        if self.composer_only
            || self.state.is_minimized()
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

pub(super) fn jump_hit(canonical: &CanonicalTranscript, body: Rect) -> Option<AIChatHit> {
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

fn jump_label(locale: Locale) -> &'static str {
    op_i18n::translate(locale, "ai.team.jumpToLatest")
}

fn row_id(instance: u64, row: &MemberRow) -> u64 {
    let mut hash = DefaultHasher::new();
    instance.hash(&mut hash);
    row.id.hash(&mut hash);
    NAMESPACE | (hash.finish() & 0x0000_FFFF_FFFF_FFFC) | 2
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
}

impl MemberControl<'_> {
    fn hit(&self) -> AIChatHit {
        if is_stop(self.id) {
            AIChatHit::StopMember(self.row.id.clone())
        } else {
            AIChatHit::ToggleMemberRecord(self.message, self.row.id.clone())
        }
    }

    fn node(&self, locale: Locale) -> Node {
        if is_stop(self.id) {
            let stop = op_i18n::translate(locale, "ai.team.stop");
            return button(format!("{stop} · {}", self.row.name), self.rect);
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
    let instance = chat.instance_id();
    for item in &canonical.items {
        let Some(team) = &item.team else { continue };
        for row in &team.rows {
            let Some(mut label) = visible_rect(row.header, body, scroll) else {
                continue;
            };
            let id = row_id(instance, row);
            if let Some(stop) = row.stop {
                label.size.x = label.size.x.min(stop.origin.x - label.origin.x);
            }
            if label.size.x > 0.0 {
                result.push(MemberControl {
                    id,
                    rect: label,
                    message: item.msg_index,
                    row,
                });
            }
            if chat.team_stop_available {
                if let Some(rect) = row.stop.and_then(|stop| visible_rect(stop, body, scroll)) {
                    result.push(MemberControl {
                        id: id | 1,
                        rect,
                        message: item.msg_index,
                        row,
                    });
                }
            }
        }
    }
    result
}

fn resolved_focus(requested: u64, controls: &[MemberControl<'_>]) -> u64 {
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
    let (x, y) = (shortcut.origin.x, shortcut.origin.y);
    cx.backend
        .fill_round_rect(shortcut, 7.0, theme.muted.with_alpha(0.55));
    cx.backend
        .stroke_round_rect(shortcut, 7.0, theme.border, 1.0);
    draw_icon(
        cx.backend,
        Icon::Users,
        Point2D::new(x + 8.0, y + 6.0),
        14.0,
        theme.muted_foreground,
        1.35,
    );
    draw_icon(
        cx.backend,
        Icon::ArrowRight,
        Point2D::new(x + shortcut.size.x - 22.0, y + 6.0),
        14.0,
        theme.muted_foreground,
        1.35,
    );
    let label = fit_footer_label(
        cx.backend,
        jump_label(panel.locale),
        11.0,
        shortcut.size.x - 55.0,
    );
    draw_label(cx, &label, 11.0, theme.foreground, x + 28.0, y + 17.0);

    if let Some(id) = panel
        .state
        .team_keyboard_focus
        .filter(|_| !panel.state.focused)
    {
        let controls = member_controls(canonical, body, scroll, panel.state);
        let id = resolved_focus(id, &controls);
        let rect = controls
            .iter()
            .find(|control| control.id == id)
            .map_or(shortcut, |control| control.rect);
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
}

fn button(label: impl Into<String>, rect: Rect) -> Node {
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
    let canonical =
        cached_canonical_transcript_owned(panel.owner, &panel.state.messages, body, panel.locale);
    let scroll = effective_offset_of(
        &canonical,
        body,
        panel.state.transcript_scroll.offset,
        panel.state.transcript_pinned,
    );
    let controls = member_controls(&canonical, body, scroll, panel.state);
    let mut nodes = Vec::with_capacity(controls.len() + 1);
    nodes.push((NodeId(JUMP_ID), button(jump_label(panel.locale), shortcut)));
    nodes.extend(
        controls
            .iter()
            .map(|control| (NodeId(control.id), control.node(panel.locale))),
    );
    if let Some((_, chat)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        chat.set_children(nodes.iter().map(|(id, _)| *id).collect::<Vec<_>>());
        tree.nodes.extend(nodes);
        if let Some(id) = panel
            .state
            .team_keyboard_focus
            .filter(|_| !panel.state.focused)
        {
            tree.focus = NodeId(resolved_focus(id, &controls));
        }
    }
}

fn apply_a11y(
    state: &mut EditorState,
    rect: Rect,
    owner: u64,
    id: u64,
    focus: bool,
    now: u64,
) -> bool {
    if !available(state, now) {
        return false;
    }
    let panel = AIChatPlaceholder::from_editor_at(state, now).owned_by(owner);
    let (body, Some(_)) = panel.transcript_rects(rect) else {
        return false;
    };
    let canonical =
        cached_canonical_transcript_owned(owner, &panel.state.messages, body, panel.locale);
    let offset = effective_offset_of(
        &canonical,
        body,
        panel.state.transcript_scroll.offset,
        panel.state.transcript_pinned,
    );
    let hit = if id == JUMP_ID {
        jump_hit(&canonical, body)
    } else {
        member_controls(&canonical, body, offset, panel.state)
            .iter()
            .find(|control| control.id == id)
            .map(MemberControl::hit)
    };
    let Some(hit) = hit else { return false };
    state.chat.team_keyboard_focus = Some(id);
    state.chat.blur_input(now);
    state.editor_ui.editor_chrome_motion.keyboard_focus = None;
    if id != JUMP_ID {
        // Keep keyboard focus in view when streamed output extends the tail.
        state.chat.transcript_scroll.offset = offset;
        state.chat.transcript_pinned = false;
    }
    if !focus && apply_chat_hit(state, hit, now) == ChatClickStep::Dirty && is_stop(id) {
        // Stay on the record even if a rejected transport later offers Stop again.
        state.chat.team_keyboard_focus = Some(id & !1);
    }
    true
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
    let changed = apply_a11y(host.navigation_state(), rect, owner, target, focus, now);
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}
