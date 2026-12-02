//! Report identities for real jobs, independently of their visual indicators.

use std::sync::atomic::{AtomicU64, Ordering};

use op_editor_core::agent_team::{TeamAssignment, TeamEvent, TeamKind, TeamMemberId, TeamUpdate};
use op_editor_core::{EditorCommand, EditorState};

use crate::{agent_identity::AgentIdentity, AbortFlag, DocSink, Progress};

static NEXT_TEAM: AtomicU64 = AtomicU64::new(1);

/// A process-local execution session. Combine the process-start namespace
/// and a counter so stale records from a restarted daemon cannot address a
/// new run. This is a correlation id, not an authentication token.
pub fn new_team_session() -> String {
    static NAMESPACE: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    let namespace = NAMESPACE.get_or_init(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    });
    let id = NEXT_TEAM.fetch_add(1, Ordering::Relaxed);
    format!("{namespace:x}-{id:x}")
}

/// Enforce the member's fence at the real writer, not just at generation.
pub(crate) struct MemberSink<'a> {
    pub sink: &'a mut dyn DocSink,
    pub abort: &'a AbortFlag,
}

impl DocSink for MemberSink<'_> {
    fn state(&self) -> &EditorState {
        self.sink.state()
    }
    fn apply(&mut self, cmd: EditorCommand) -> bool {
        self.sink.apply_if_running(cmd, self.abort)
    }
    fn begin_undo_batch(&mut self) {
        self.sink.begin_undo_batch();
    }
    fn end_undo_batch(&mut self) {
        self.sink.end_undo_batch();
    }
    fn is_buffered(&self) -> bool {
        self.sink.is_buffered()
    }
}

#[derive(Clone)]
pub struct TeamMember {
    pub id: TeamMemberId,
    pub kind: TeamKind,
}

impl TeamMember {
    pub fn new(session_id: &str, index: usize, kind: TeamKind) -> Self {
        Self {
            id: TeamMemberId {
                session_id: session_id.into(),
                index,
            },
            kind,
        }
    }

    pub fn event(&self, update: TeamUpdate) -> TeamEvent {
        TeamEvent::new(self.id.clone(), self.kind, update)
    }

    pub(crate) fn progress(&self, update: TeamUpdate) -> Progress {
        Progress::Team(self.event(update))
    }
}

pub fn assignment(
    identity: &AgentIdentity,
    label: String,
    tasks: Vec<String>,
    model: Option<String>,
) -> TeamUpdate {
    let model = model.filter(|value| !crate::is_acp_capability_marker(value));
    TeamUpdate::Queued {
        assignment: TeamAssignment {
            name: identity.name.clone(),
            color: identity.color.clone(),
            label,
            tasks,
            model,
        },
    }
}
