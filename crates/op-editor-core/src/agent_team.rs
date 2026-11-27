//! Versioned worker lifecycle shared by the editor and its AI hosts.
//!
//! The identity addresses an execution record, not a canvas cursor, a
//! provider conversation or a reusable semaphore slot. A commit is emitted
//! only after a live document writer accepts it.

use serde::{Deserialize, Serialize};

pub const AGENT_TEAM_WIRE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TeamMemberId {
    pub session_id: String,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamKind {
    ScreenSplit,
    WholeDesignVariants,
    DesktopSubAgents,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberStatus {
    Queued,
    Running,
    RetryQueued,
    Finished(TeamOutcome),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberResult {
    pub task: String,
    pub node_count: usize,
    /// `None` means the result stayed in the direction's private draft.
    pub node_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRecord {
    pub id: TeamMemberId,
    pub kind: TeamKind,
    pub parent: Option<TeamMemberId>,
    pub assignment: TeamAssignment,
    pub status: MemberStatus,
    pub results: Vec<MemberResult>,
    pub detail: Option<String>,
}

/// Apply a receipt in stream order. A terminal member stays terminal, and a
/// missing admission cannot be reconstructed from later progress or artwork.
pub fn record_event(records: &mut Vec<MemberRecord>, event: TeamEvent) -> bool {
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
        }
    }
    true
}

impl crate::ChatState {
    /// The current user's turn owns the roster even when it also has worker
    /// transcript bubbles. The host has already resolved the bound chat tab.
    pub fn record_team_event(&mut self, event: TeamEvent) -> bool {
        let start = self
            .messages
            .iter()
            .rposition(|msg| msg.role == crate::ChatRole::User)
            .map_or(0, |index| index + 1);
        self.messages[start..]
            .iter_mut()
            .find(|msg| msg.role == crate::ChatRole::Assistant)
            .is_some_and(|msg| record_event(&mut msg.team_members, event))
    }
}
