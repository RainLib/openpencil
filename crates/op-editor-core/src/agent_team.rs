//! Versioned worker lifecycle shared by the editor and its AI hosts.
//!
//! The identity addresses an execution record, not a canvas cursor, a
//! provider conversation or a reusable semaphore slot. A commit is emitted
//! only after a live document writer accepts it.

use serde::{Deserialize, Serialize};

pub const AGENT_TEAM_WIRE_VERSION: u32 = 1;
pub const STOP_TEAM_MEMBER_ROUTE: &str = "/api/ai/team/stop";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StopMemberRequest {
    pub control_token: String,
    pub member: TeamMemberId,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StopRunRequest {
    pub control_token: String,
    pub scope: StopRunScope,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopRunScope {
    Run,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TeamMemberId {
    pub session_id: String,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamKind {
    ScreenSplit,
    WholeDesignVariants,
    DesktopSubAgents,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamAssignment {
    pub name: String,
    pub color: String,
    pub label: String,
    pub tasks: Vec<String>,
    /// The selected model, if the provider exposes it. `None` means
    /// provider default, not a fabricated provider-reported model.
    pub model: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamOutcome {
    Completed,
    Partial,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "phase",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TeamUpdate {
    Queued {
        assignment: TeamAssignment,
    },
    Started,
    /// Work has yielded its slot and is waiting for the last retry.
    RetryQueued,
    /// Output is in an isolated direction, not in the live document.
    Staged {
        task: String,
        node_count: usize,
    },
    Committed {
        task: String,
        node_count: usize,
        /// Live, post-remap ids at the instant of the write. Later edits
        /// (including the run's own polish pass) can replace them.
        node_ids: Vec<String>,
    },
    Finished {
        outcome: TeamOutcome,
        detail: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamEvent {
    pub v: u32,
    pub member: TeamMemberId,
    pub kind: TeamKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<TeamMemberId>,
    #[serde(flatten)]
    pub update: TeamUpdate,
}

impl TeamEvent {
    pub fn new(member: TeamMemberId, kind: TeamKind, update: TeamUpdate) -> Self {
        Self {
            v: AGENT_TEAM_WIRE_VERSION,
            member,
            kind,
            parent: None,
            update,
        }
    }

    pub fn decode(value: &serde_json::Value) -> Option<Self> {
        let event: Self = serde_json::from_value(value.clone()).ok()?;
        (event.v == AGENT_TEAM_WIRE_VERSION).then_some(event)
    }

    /// A direction's inner workers write only to its private document.
    /// Do not advertise private ids as live results.
    pub fn within_direction(mut self, parent: TeamMemberId) -> Self {
        self.parent = Some(parent);
        if let TeamUpdate::Committed {
            task, node_count, ..
        } = self.update
        {
            self.update = TeamUpdate::Staged { task, node_count };
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberStatus {
    Queued,
    Running,
    RetryQueued,
    Finished(TeamOutcome),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberResult {
    pub task: String,
    pub node_count: usize,
    /// `None` means the result stayed in the direction's private draft.
    pub node_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberRecord {
    pub id: TeamMemberId,
    pub kind: TeamKind,
    pub parent: Option<TeamMemberId>,
    pub assignment: TeamAssignment,
    pub status: MemberStatus,
    pub results: Vec<MemberResult>,
    pub detail: Option<String>,
    pub narration: String,
    pub stop_requested: bool,
    pub controllable: bool,
}

impl MemberRecord {
    pub fn has_conversation(&self) -> bool {
        self.kind == TeamKind::WholeDesignVariants && self.parent.is_none()
    }

    pub fn can_stop(&self) -> bool {
        self.controllable
            && !self.stop_requested
            && !matches!(self.status, MemberStatus::Finished(_))
    }
}

/// Apply a receipt in stream order. A terminal member stays terminal, and a
/// missing admission cannot be reconstructed from later progress or artwork.
pub fn record_event(records: &mut Vec<MemberRecord>, event: TeamEvent, controllable: bool) -> bool {
    let existing = records.iter_mut().find(|member| member.id == event.member);
    let Some(member) = existing else {
        if let TeamUpdate::Queued { assignment } = event.update {
            records.push(MemberRecord {
                id: event.member,
                kind: event.kind,
                parent: event.parent,
                assignment,
                status: MemberStatus::Queued,
                results: Vec::new(),
                detail: None,
                narration: String::new(),
                stop_requested: false,
                controllable,
            });
            return true;
        }
        return false;
    };
    if matches!(member.status, MemberStatus::Finished(_)) || member.kind != event.kind {
        return false;
    }
    match event.update {
        TeamUpdate::Queued { .. } => return false,
        TeamUpdate::Started => member.status = MemberStatus::Running,
        TeamUpdate::RetryQueued => member.status = MemberStatus::RetryQueued,
        TeamUpdate::Staged { task, node_count } => member.results.push(MemberResult {
            task,
            node_count,
            node_ids: None,
        }),
        TeamUpdate::Committed {
            task,
            node_count,
            node_ids,
        } => member.results.push(MemberResult {
            task,
            node_count,
            node_ids: Some(node_ids),
        }),
        TeamUpdate::Finished { outcome, detail } => {
            member.status = MemberStatus::Finished(outcome);
            member.detail = detail;
            member.stop_requested = false;
        }
    }
    true
}

impl crate::ChatState {
    fn current_team_message_mut(&mut self) -> Option<&mut crate::ChatMessage> {
        let start = self
            .messages
            .iter()
            .rposition(|msg| msg.role == crate::ChatRole::User)
            .map_or(0, |index| index + 1);
        self.messages[start..]
            .iter_mut()
            .find(|msg| msg.role == crate::ChatRole::Assistant)
    }

    /// The current user's turn owns the roster even when it also has worker
    /// transcript bubbles. The host has already resolved the bound chat tab.
    pub fn record_team_event(&mut self, event: TeamEvent) -> bool {
        let controllable = self.team_stop_available;
        let changed = self
            .current_team_message_mut()
            .is_some_and(|msg| record_event(&mut msg.team_members, event, controllable));
        if changed {
            self.refresh_team_conversation();
        }
        changed
    }

    pub fn record_team_narration(&mut self, id: &TeamMemberId, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let Some(member) = self.current_team_message_mut().and_then(|message| {
            message.team_members.iter_mut().find(|member| {
                &member.id == id
                    && member.has_conversation()
                    && !matches!(member.status, MemberStatus::Finished(_))
            })
        }) else {
            return false;
        };
        if !member.narration.is_empty() {
            member.narration.push('\n');
        }
        member.narration.push_str(text);
        self.refresh_team_conversation();
        true
    }

    pub fn toggle_member_record(&mut self, message: usize, id: TeamMemberId) -> bool {
        let message = self.transcript_source_index(message);
        let Some(message) = self.messages.get_mut(message) else {
            return false;
        };
        if !message.team_members.iter().any(|member| member.id == id) {
            return false;
        }
        message.open_team_member = if message.open_team_member.as_ref() == Some(&id) {
            None
        } else {
            Some(id)
        };
        self.refresh_team_conversation();
        true
    }

    pub fn request_member_stop(&mut self, id: &TeamMemberId) -> bool {
        if !self.team_stop_available {
            return false;
        }
        let Some(member) = self
            .messages
            .iter_mut()
            .rev()
            .flat_map(|message| &mut message.team_members)
            .find(|member| &member.id == id)
        else {
            return false;
        };
        if !member.can_stop() {
            return false;
        }
        member.stop_requested = true;
        self.pending_team_stops.push(id.clone());
        self.refresh_team_conversation();
        true
    }

    pub fn member_stop_not_accepted(&mut self, id: &TeamMemberId) {
        if let Some(member) = self
            .messages
            .iter_mut()
            .rev()
            .flat_map(|message| &mut message.team_members)
            .find(|member| &member.id == id && !matches!(member.status, MemberStatus::Finished(_)))
        {
            member.stop_requested = false;
            self.refresh_team_conversation();
        }
    }

    pub fn finish_active_team(&mut self, outcome: TeamOutcome, detail: Option<&str>) {
        for member in self
            .messages
            .iter_mut()
            .flat_map(|message| &mut message.team_members)
        {
            if !matches!(member.status, MemberStatus::Finished(_)) {
                member.status = MemberStatus::Finished(outcome);
                member.stop_requested = false;
                member.detail = detail.map(str::to_owned);
            }
        }
        self.pending_team_stops.clear();
        self.refresh_team_conversation();
    }
}

/// An explicit Home or workspace route wins. The online capability still
/// decides before the request goes out, and the daemon re-checks it.
/// Returns whether this send uses the composer's version model settings.
pub fn pin_composer_team_route(state: &mut crate::EditorState) -> bool {
    // Pin an explicit choice even if its catalog changed. The host must
    // reject a now-unsupported serial request, not run a different turn.
    let count = state.chat.sequential_exploration_count();
    if state.chat.launch_route == crate::LaunchRoute::Auto && count != 0 {
        state.chat.launch_route = crate::LaunchRoute::SequentialVariants(count);
        return true;
    }
    if state.chat.launch_route == crate::LaunchRoute::Auto
        && state.chat.team_build_separate
        && state.chat.agent_team_size >= 2
        && !state.editor_ui.home.variants_unavailable
    {
        state.chat.launch_route = crate::LaunchRoute::Variants(crate::clamp_variant_count(
            state.chat.agent_team_size.min(u8::MAX.into()) as u8,
        ));
        true
    } else {
        false
    }
}
