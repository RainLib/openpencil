//! A display projection over one real member's run, never a provider turn.

use super::{ChatMessage, ChatRole, ChatState};
use crate::agent_team::{MemberRecord, MemberStatus, TeamMemberId};

#[derive(Debug, Clone, Default)]
pub(crate) struct TeamConversation(Option<Box<Selected>>);

#[derive(Debug, Clone)]
struct Selected {
    member: TeamMemberId,
    source: usize,
    messages: Vec<ChatMessage>,
    all_scroll: (f32, bool),
}

impl ChatState {
    pub fn selected_team_member(&self) -> Option<&TeamMemberId> {
        self.team_conversation.0.as_ref().map(|view| &view.member)
    }

    pub fn team_conversation_roster(&self) -> &[MemberRecord] {
        let message = if let Some(view) = &self.team_conversation.0 {
            self.messages.get(view.source)
        } else {
            self.messages.iter().rev().find(|message| {
                message
                    .team_members
                    .iter()
                    .any(MemberRecord::has_conversation)
            })
        };
        message.map_or(&[], |message| &message.team_members)
    }

    pub fn transcript_messages(&self) -> &[ChatMessage] {
        self.team_conversation
            .0
            .as_ref()
            .map_or(&self.messages, |view| &view.messages)
    }

    pub(crate) fn transcript_source_index(&self, index: usize) -> usize {
        self.team_conversation
            .0
            .as_ref()
            .map_or(index, |view| view.source)
    }

    pub fn select_team_conversation(&mut self, member: Option<TeamMemberId>) -> bool {
        let was_open = std::mem::take(&mut self.team_conversation_menu_open);
        if member.as_ref() == self.selected_team_member() {
            return was_open;
        }
        if let Some(member) = member {
            let Some((source, message)) = self.messages.iter().enumerate().find(|(_, msg)| {
                msg.team_members
                    .iter()
                    .any(|row| row.id == member && row.has_conversation())
            }) else {
                return was_open;
            };
            let Some(assistant) = project_reply(message, &member) else {
                return was_open;
            };
            let follow = assistant.streaming;
            let mut messages = Vec::with_capacity(2);
            if let Some(user) = self.messages[..source]
                .iter()
                .rfind(|m| m.role == ChatRole::User)
            {
                messages.push(user.clone());
            }
            messages.push(assistant);
            let all_scroll = self.team_conversation.0.as_ref().map_or(
                (self.transcript_scroll.offset, self.transcript_pinned),
                |view| view.all_scroll,
            );
            self.team_conversation.0 = Some(Box::new(Selected {
                member,
                source,
                messages,
                all_scroll,
            }));
            self.transcript_scroll.offset = 0.0;
            self.transcript_pinned = follow;
        } else if let Some(view) = self.team_conversation.0.take() {
            (self.transcript_scroll.offset, self.transcript_pinned) = view.all_scroll;
        }
        self.transcript_selection = None;
        true
    }

    pub(crate) fn refresh_team_conversation(&mut self) {
        let Some(view) = &mut self.team_conversation.0 else {
            return;
        };
        if let Some(reply) = self
            .messages
            .get(view.source)
            .and_then(|message| project_reply(message, &view.member))
        {
            *view
                .messages
                .last_mut()
                .expect("selected conversation has a reply") = reply;
        } else {
            self.select_team_conversation(None);
        }
    }
}

// Initial opening and stream updates share the same projection code.
#[inline(never)]
fn project_reply(source: &ChatMessage, id: &TeamMemberId) -> Option<ChatMessage> {
    let member = source
        .team_members
        .iter()
        .find(|row| &row.id == id && row.has_conversation())?;
    let mut reply = ChatMessage::assistant(member.narration.clone());
    reply.agent_name = Some(member.assignment.name.clone());
    reply.agent_color = Some(member.assignment.color.clone());
    reply.streaming = !matches!(member.status, MemberStatus::Finished(_));
    reply.team_members.extend(
        source
            .team_members
            .iter()
            .filter(|row| &row.id == id || row.parent.as_ref() == Some(id))
            .cloned(),
    );
    if let Some(open) = &source.open_team_member {
        if reply.team_members.iter().any(|row| &row.id == open) {
            reply.open_team_member = Some(open.clone());
        }
    }
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_team::{TeamAssignment, TeamEvent, TeamKind, TeamOutcome, TeamUpdate};

    fn member(session: &str, index: usize) -> TeamMemberId {
        TeamMemberId {
            session_id: session.into(),
            index,
        }
    }

    fn event(member: &TeamMemberId, update: TeamUpdate) -> TeamEvent {
        TeamEvent::new(member.clone(), TeamKind::WholeDesignVariants, update)
    }

    fn queued() -> TeamUpdate {
        TeamUpdate::Queued {
            assignment: TeamAssignment {
                name: "Same name".into(),
                label: "Same card".into(),
                color: "#AABBCC".into(),
                model: Some("fixture model".into()),
                tasks: vec![],
            },
        }
    }

    #[test]
    fn team_conversation_isolates_history_and_restores_the_all_agents_view() {
        let old = member("old", 0);
        let a = member("current", 0);
        let b = member("current", 1);
        let nested = member("nested", 0);
        let mut chat = ChatState::default();
        chat.messages.push(ChatMessage::user("older prompt"));
        chat.messages
            .push(ChatMessage::assistant("older aggregate"));
        assert!(chat.record_team_event(event(&old, queued())));
        assert!(chat.record_team_narration(&old, "only the older member"));
        chat.messages.push(ChatMessage::user("actual newer prompt"));
        chat.messages
            .push(ChatMessage::assistant("unscoped aggregate"));
        assert!(chat.record_team_event(event(&a, queued())));
        assert!(chat.record_team_event(event(&b, queued())));
        assert!(chat.record_team_event(event(&nested, queued()).within_direction(b.clone())));
        assert!(!chat.record_team_narration(&old, "late old traffic"));
        assert!(!chat.record_team_narration(&nested, "not a direction transcript"));
        assert!(!chat.record_team_narration(&member("another", 0), "never admitted"));
        assert!(chat.record_team_narration(&a, "A-only"));
        assert!(chat.record_team_narration(&b, "B-only"));
        chat.transcript_scroll.offset = 53.0;
        chat.transcript_pinned = false;
        chat.set_input_text("unsent draft");

        assert!(chat.select_team_conversation(Some(b.clone())));
        let transcript = chat.transcript_messages();
        assert_eq!(transcript[0].content, "actual newer prompt");
        assert_eq!(transcript[1].content, "B-only");
        assert_eq!(
            transcript[1]
                .team_members
                .iter()
                .map(|m| &m.id)
                .collect::<Vec<_>>(),
            [&b, &nested]
        );
        assert!(chat.toggle_member_record(1, b.clone()));
        assert_eq!(chat.messages[3].open_team_member.as_ref(), Some(&b));
        assert!(chat.record_team_narration(&a, "more from A"));
        assert!(chat.record_team_narration(&b, "next from B"));
        assert_eq!(chat.transcript_messages()[1].content, "B-only\nnext from B");

        assert!(chat.request_member_stop(&b));
        assert_eq!(chat.pending_team_stops, [b.clone()]);
        assert!(chat.transcript_messages()[1].team_members[0].stop_requested);
        assert!(!chat.messages[3].team_members[0].stop_requested);
        assert!(chat.record_team_event(event(
            &b,
            TeamUpdate::Finished {
                outcome: TeamOutcome::Stopped,
                detail: None,
            }
        )));
        assert!(!chat.record_team_narration(&b, "late after stop"));
        assert!(!chat.transcript_messages()[1].streaming);

        assert!(chat.select_team_conversation(Some(old)));
        assert_eq!(chat.transcript_messages()[0].content, "older prompt");
        assert_eq!(
            chat.transcript_messages()[1].content,
            "only the older member"
        );
        assert!(chat.select_team_conversation(None));
        assert_eq!(chat.transcript_messages()[3].content, "unscoped aggregate");
        assert_eq!(chat.transcript_scroll.offset, 53.0);
        assert!(!chat.transcript_pinned);
        assert_eq!(chat.input.text(), "unsent draft");
        assert!(chat.pending_send.is_none());
    }
}
