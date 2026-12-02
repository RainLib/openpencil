//! Compact, expandable transcript records for scheduled design work.

use op_editor_core::agent_team::{MemberRecord, MemberStatus, TeamKind, TeamMemberId, TeamOutcome};
use op_editor_core::{ChatMessage, Locale};

use super::ai_chat_panel_controls::draw_label;
use super::ai_chat_panel_footer::fit_footer_label;
use super::ai_chat_transcript_hit::TranscriptHit;
use super::ai_chat_transcript_text::wrap_units;
use super::icons::{draw_icon, Icon};
use super::PaintCx;
use crate::theme::Theme;
use crate::{Point2D, Rect};

const ROW_HEIGHT: f32 = 37.0;
const LINE: f32 = 15.0;

pub(crate) struct TeamRecords {
    title: String,
    stop_label: String,
    open_label: &'static str,
    pub(super) origin: Point2D,
    pub(super) rows: Vec<MemberRow>,
}

pub(super) struct MemberRow {
    pub(super) header: Rect,
    pub(super) stop: Option<Rect>,
    pub(super) conversation: Option<Rect>,
    pub(super) id: TeamMemberId,
    pub(super) status: String,
    pub(super) name: String,
    color: String,
    pub(super) caption: String,
    pub(super) open: bool,
    pub(super) details: Vec<String>,
    pub(super) results: Vec<ResultLink>,
}

pub(super) struct ResultLink {
    pub(super) index: usize,
    pub(super) rect: Rect,
    pub(super) lines: std::ops::Range<usize>,
}

impl TeamRecords {
    pub(crate) fn layout(
        message: &ChatMessage,
        body: Rect,
        y: &mut f32,
        locale: Locale,
    ) -> Option<Self> {
        if message.team_members.is_empty() {
            return None;
        }
        let origin = Point2D::new(body.origin.x, *y);
        *y += 22.0;
        let rows = message
            .team_members
            .iter()
            .map(|member| {
                let indent = if member.parent.is_some() { 12.0 } else { 0.0 };
                let width = (body.size.x - indent).max(0.0);
                let header = Rect::xywh(body.origin.x + indent, *y, width, ROW_HEIGHT);
                let stop = (member.can_stop() && width >= 170.0)
                    .then(|| Rect::xywh(header.origin.x + width - 53.0, *y + 7.0, 47.0, 22.0));
                let open = message.open_team_member.as_ref() == Some(&member.id);
                let mut results = Vec::new();
                let mut details = Vec::new();
                if open {
                    let budget = ((width - 24.0) / 6.3).max(1.0) as u32;
                    for (line, result) in detail_lines(member, locale) {
                        let first = details.len();
                        details.extend(wrap_units(&line, budget));
                        if let Some(index) = result.filter(|_| details.len() > first) {
                            results.push(ResultLink {
                                index,
                                rect: Rect::xywh(
                                    header.origin.x + 7.0,
                                    header.origin.y + ROW_HEIGHT + 4.0 + first as f32 * LINE,
                                    (width - 16.0).max(0.0),
                                    (details.len() - first) as f32 * LINE,
                                ),
                                lines: first..details.len(),
                            });
                        }
                    }
                }
                *y += ROW_HEIGHT + 4.0;
                if open {
                    *y += details.len() as f32 * LINE + 6.0;
                }
                let conversation =
                    (open && member.has_conversation() && width >= 100.0).then(|| {
                        let rect =
                            Rect::xywh(header.origin.x + 10.0, *y, (width - 20.0).min(148.0), 24.0);
                        *y += 28.0;
                        rect
                    });
                let kind = match member.kind {
                    TeamKind::ScreenSplit => "ai.team.screenSplit",
                    TeamKind::WholeDesignVariants => "ai.team.wholeVariant",
                    TeamKind::DesktopSubAgents => "ai.team.subAgent",
                };
                let committed = member
                    .results
                    .iter()
                    .filter(|result| result.node_ids.is_some())
                    .count();
                let summary = if committed == 0 {
                    member.assignment.label.clone()
                } else {
                    let count = committed.to_string();
                    op_i18n::translate_with(locale, "ai.team.commitCount", &[("count", &count)])
                };
                MemberRow {
                    header,
                    stop,
                    conversation,
                    id: member.id.clone(),
                    status: op_i18n::translate(locale, status_key(member)).into(),
                    name: member.assignment.name.clone(),
                    color: member.assignment.color.clone(),
                    caption: format!("{} · {summary}", op_i18n::translate(locale, kind)),
                    open,
                    details,
                    results,
                }
            })
            .collect();
        Some(Self {
            title: op_i18n::translate(locale, "ai.team.title").into(),
            stop_label: op_i18n::translate(locale, "ai.team.stop").into(),
            open_label: op_i18n::translate(locale, "ai.team.openConversation"),
            origin,
            rows,
        })
    }

    pub(crate) fn hit(&self, msg_index: usize, point: Point2D) -> Option<TranscriptHit> {
        for row in &self.rows {
            if let Some(result) = row.results.iter().find(|link| link.rect.contains(point)) {
                return Some(TranscriptHit::RevealTeamResult(
                    msg_index,
                    row.id.clone(),
                    result.index,
                ));
            }
        }
        if let Some(row) = self
            .rows
            .iter()
            .find(|row| row.conversation.is_some_and(|rect| rect.contains(point)))
        {
            return Some(TranscriptHit::OpenTeamConversation(row.id.clone()));
        }
        let row = self.rows.iter().find(|row| row.header.contains(point))?;
        if row.stop.is_some_and(|stop| stop.contains(point)) {
            return Some(TranscriptHit::StopMember(row.id.clone()));
        }
        Some(TranscriptHit::ToggleMemberRecord(msg_index, row.id.clone()))
    }

    pub(crate) fn paint(&self, cx: &mut PaintCx<'_>, theme: &Theme) {
        draw_label(
            cx,
            &self.title,
            12.0,
            theme.foreground,
            self.origin.x,
            self.origin.y + 14.0,
        );
        for row in &self.rows {
            let r = row.header;
            let (x, y) = (r.origin.x, r.origin.y);
            if row.open {
                cx.backend
                    .fill_round_rect(r, 7.0, theme.muted.with_alpha(0.7));
            }
            cx.backend
                .stroke_round_rect(r, 7.0, theme.border.with_alpha(0.75), 1.0);
            draw_icon(
                cx.backend,
                if row.open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                Point2D::new(x + 6.0, y + 8.0),
                11.0,
                theme.muted_foreground,
                1.35,
            );
            let color = crate::util::parse_hex_color(&row.color).unwrap_or(theme.muted_foreground);
            cx.backend
                .fill_round_rect(Rect::xywh(x + 21.0, y + 10.0, 6.0, 6.0), 3.0, color);
            let right = row
                .stop
                .map_or(x + r.size.x - 8.0, |stop| stop.origin.x - 5.0);
            let name = fit_footer_label(
                cx.backend,
                &format!("{} · {}", row.name, row.status),
                11.0,
                right - x - 33.0,
            );
            let caption = fit_footer_label(cx.backend, &row.caption, 10.0, right - x - 33.0);
            draw_label(cx, &name, 11.0, theme.foreground, x + 33.0, y + 15.0);
            draw_label(
                cx,
                &caption,
                10.0,
                theme.muted_foreground,
                x + 33.0,
                y + 29.0,
            );
            if let Some(stop) = row.stop {
                cx.backend.fill_round_rect(stop, 5.0, theme.muted);
                draw_label(
                    cx,
                    &self.stop_label,
                    10.0,
                    theme.foreground,
                    stop.origin.x + 8.0,
                    stop.origin.y + 14.0,
                );
            }
            for (index, line) in row.details.iter().enumerate() {
                let color = if row.results.iter().any(|link| link.lines.contains(&index)) {
                    theme.primary
                } else {
                    theme.muted_foreground
                };
                draw_label(
                    cx,
                    line,
                    11.0,
                    color,
                    x + 10.0,
                    y + ROW_HEIGHT + 16.0 + LINE * index as f32,
                );
            }
            if let Some(target) = row.conversation {
                cx.backend.fill_round_rect(target, 5.0, theme.muted);
                let label =
                    fit_footer_label(cx.backend, self.open_label, 11.0, target.size.x - 16.0);
                draw_label(
                    cx,
                    &label,
                    11.0,
                    theme.foreground,
                    target.origin.x + 8.0,
                    target.origin.y + 16.0,
                );
            }
        }
    }
}

fn status_key(member: &MemberRecord) -> &'static str {
    if member.stop_requested {
        return "ai.team.stopping";
    }
    match member.status {
        MemberStatus::Queued => "ai.team.queued",
        MemberStatus::Running => "ai.team.running",
        MemberStatus::RetryQueued => "ai.team.retrying",
        MemberStatus::Finished(TeamOutcome::Completed) => "ai.team.completed",
        MemberStatus::Finished(TeamOutcome::Partial) => "ai.team.partial",
        MemberStatus::Finished(TeamOutcome::Failed) => "ai.team.failed",
        MemberStatus::Finished(TeamOutcome::Stopped) => "ai.team.stopped",
    }
}

fn detail_lines(member: &MemberRecord, locale: Locale) -> Vec<(String, Option<usize>)> {
    let session = format!("{}/{}", member.id.session_id, member.id.index);
    let model = member
        .assignment
        .model
        .as_deref()
        .unwrap_or_else(|| op_i18n::translate(locale, "ai.team.providerDefault"));
    let mut lines = vec![
        (
            op_i18n::translate_with(locale, "ai.team.model", &[("value", model)]),
            None,
        ),
        (
            op_i18n::translate_with(locale, "ai.team.session", &[("value", &session)]),
            None,
        ),
    ];
    lines.extend(member.assignment.tasks.iter().map(|task| {
        (
            op_i18n::translate_with(locale, "ai.team.task", &[("value", task)]),
            None,
        )
    }));
    lines.extend(member.results.iter().enumerate().map(|(index, result)| {
        let count = result.node_count.to_string();
        let key = if result.node_ids.is_some() {
            "ai.team.liveResult"
        } else {
            "ai.team.stagedResult"
        };
        let label =
            op_i18n::translate_with(locale, key, &[("task", &result.task), ("count", &count)]);
        (
            label,
            result
                .node_ids
                .as_ref()
                .filter(|ids| !ids.is_empty())
                .map(|_| index),
        )
    }));
    if let Some(detail) = &member.detail {
        lines.push((detail.clone(), None));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::agent_team::{TeamAssignment, TeamEvent, TeamUpdate};
    use op_editor_core::ChatState;

    #[test]
    fn team_record_toggles_and_only_a_live_member_offers_stop() {
        let id = TeamMemberId {
            session_id: "fixture-run".into(),
            index: 0,
        };
        let update = |update| TeamEvent::new(id.clone(), TeamKind::ScreenSplit, update);
        let mut chat = ChatState::default();
        chat.messages.push(ChatMessage::assistant_streaming());
        chat.record_team_event(update(TeamUpdate::Queued {
            assignment: TeamAssignment {
                name: "Mochi".into(),
                color: "#4ECDC4".into(),
                label: "Cart".into(),
                tasks: vec!["Cart items".into()],
                model: Some("scripted-model".into()),
            },
        }));
        chat.record_team_event(update(TeamUpdate::Started));
        chat.record_team_event(update(TeamUpdate::Staged {
            task: "Unpublished option".into(),
            node_count: 2,
        }));
        chat.record_team_event(update(TeamUpdate::Committed {
            task: "Cart items".into(),
            node_ids: vec!["n2".into()],
            node_count: 1,
        }));
        let body = Rect::xywh(0.0, 0.0, 340.0, 200.0);
        let layout = |chat: &ChatState| {
            TeamRecords::layout(&chat.messages[0], body, &mut 0.0, Locale::EnUs).unwrap()
        };
        let first = layout(&chat);
        assert!(
            first.rows[0].results.is_empty(),
            "collapsed record has no links"
        );
        let stop = first.rows[0].stop.unwrap();
        assert_eq!(
            first.hit(0, stop.origin + stop.size * 0.5),
            Some(TranscriptHit::StopMember(id.clone()))
        );
        assert!(chat.toggle_member_record(0, id.clone()));
        let expanded = layout(&chat);
        assert_eq!(
            expanded.rows[0].results.len(),
            1,
            "staged results are not links"
        );
        let receipt = expanded.rows[0].results[0].rect;
        assert_eq!(
            expanded.hit(0, receipt.origin + receipt.size * 0.5),
            Some(TranscriptHit::RevealTeamResult(0, id.clone(), 1))
        );
        assert!(layout(&chat).rows[0]
            .details
            .iter()
            .any(|line| line.contains("scripted-model")));
        assert!(chat.request_member_stop(&id));
        assert!(layout(&chat).rows[0].stop.is_none());
        chat.record_team_event(update(TeamUpdate::Finished {
            outcome: TeamOutcome::Stopped,
            detail: None,
        }));
        let terminal = layout(&chat);
        assert_eq!(terminal.rows[0].status, "Stopped");
        assert!(terminal.rows[0]
            .details
            .iter()
            .any(|line| line.contains("Committed")));
        assert!(!chat.request_member_stop(&id));
    }
}
