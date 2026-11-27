//! Execution reporter for the classic concurrent screen-group phase.

use std::cell::Cell;

use op_editor_core::agent_team::{TeamKind, TeamOutcome, TeamUpdate};

use crate::abort::MemberAbort;
use crate::agent_identity::AgentIdentity;
use crate::plan::OrchestratorPlan;
use crate::screen_groups::ScreenGroup;
use crate::team::{assignment, new_team_session, TeamMember};
use crate::{AbortFlag, Progress, SubtaskOutcome};

#[derive(Default)]
pub(crate) struct ScreenTeam {
    members: Vec<(TeamMember, Cell<bool>, MemberAbort)>,
}

impl ScreenTeam {
    pub(crate) fn new(identities: &[AgentIdentity], parent: &AbortFlag) -> Self {
        if identities.is_empty() {
            return Self::default();
        }
        let session = new_team_session();
        Self {
            members: (0..identities.len())
                .map(|i| {
                    let member = TeamMember::new(&session, i, TeamKind::ScreenSplit);
                    let abort = parent.register_member(&member.id);
                    (member, Cell::new(false), abort)
                })
                .collect(),
        }
    }

    pub(crate) fn emit(&self, index: usize, update: TeamUpdate, emit: &mut dyn FnMut(Progress)) {
        if let Some((member, finished, control)) = self.members.get(index) {
            if !finished.get() {
                finished.set(matches!(update, TeamUpdate::Finished { .. }));
                if finished.get() {
                    control.close();
                }
                emit(member.progress(update));
            }
        }
    }

    pub(crate) fn abort(&self, index: usize) -> Option<&AbortFlag> {
        self.members.get(index).map(|(_, _, abort)| &abort.flag)
    }

    pub(crate) fn subtask_stopped(&self, groups: &[ScreenGroup], index: usize) -> bool {
        groups
            .iter()
            .position(|group| group.indices.contains(&index))
            .and_then(|index| self.abort(index))
            .is_some_and(AbortFlag::is_set)
    }

    pub(crate) fn queued(
        &self,
        index: usize,
        group: &ScreenGroup,
        identity: &AgentIdentity,
        subtasks: &[(String, String)],
        model: Option<String>,
        emit: &mut dyn FnMut(Progress),
    ) {
        self.emit(
            index,
            assignment(
                identity,
                group.screen.clone(),
                subtasks.iter().map(|(_, label)| label.clone()).collect(),
                model,
            ),
            emit,
        );
    }

    pub(crate) fn finish<'a>(
        &self,
        index: usize,
        outcomes: impl Iterator<Item = &'a SubtaskOutcome>,
        stopped: bool,
        emit: &mut dyn FnMut(Progress),
    ) {
        let mut has_content = false;
        let mut detail = None;
        for outcome in outcomes {
            has_content |= outcome.node_count > 0;
            if detail.is_none() {
                detail = outcome.error.clone();
            }
        }
        let stopped = stopped || self.abort(index).is_some_and(AbortFlag::is_set);
        let outcome = match (stopped, has_content, detail.is_some()) {
            (true, _, _) => TeamOutcome::Stopped,
            (false, true, false) => TeamOutcome::Completed,
            (false, true, true) => TeamOutcome::Partial,
            (false, false, _) => TeamOutcome::Failed,
        };
        self.emit(index, TeamUpdate::Finished { outcome, detail }, emit);
    }

    pub(crate) fn finish_after_salvage(
        &self,
        groups: &[ScreenGroup],
        plan: &OrchestratorPlan,
        outcomes: &[SubtaskOutcome],
        abort: &AbortFlag,
        emit: &mut dyn FnMut(Progress),
    ) {
        for (index, group) in groups.iter().enumerate().take(self.members.len()) {
            let group_outcomes = group.indices.iter().filter_map(|&i| {
                outcomes
                    .iter()
                    .find(|outcome| outcome.id == plan.subtasks[i].id)
            });
            self.finish(index, group_outcomes, abort.is_set(), emit);
        }
    }
}
