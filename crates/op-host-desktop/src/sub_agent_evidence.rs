//! Joins provider-thread receipts with editor-thread commit receipts.

use std::sync::mpsc::Receiver;

use op_ai::chat_provider::StopReason;
use op_editor_core::agent_team::{TeamOutcome, TeamUpdate};
use op_editor_host_core::chat::ChatWorkerEvent;
use op_host_native::WidgetHostNative;
use op_orchestrator::team::TeamMember;

pub(crate) struct SubAgentEvidence {
    pub member: TeamMember,
    pub committed: usize,
    rx: Receiver<ChatWorkerEvent>,
    started: bool,
    terminal: Option<(Option<StopReason>, Option<String>)>,
    stopped: bool,
}

impl SubAgentEvidence {
    pub(super) fn new(member: TeamMember, rx: Receiver<ChatWorkerEvent>) -> Self {
        Self {
            member,
            rx,
            committed: 0,
            started: false,
            terminal: None,
            stopped: false,
        }
    }

    pub(super) fn poll_starts(&mut self, host: &mut WidgetHostNative, tab: Option<usize>) -> bool {
        if self.stopped {
            return false;
        }
        let mut changed = false;
        while let Ok(event) = self.rx.try_recv() {
            match event {
                ChatWorkerEvent::Started => {
                    self.started = true;
                    changed |= record(host, tab, &self.member, TeamUpdate::Started);
                }
                ChatWorkerEvent::Finished { reason, error } => {
                    self.terminal = Some((reason, error))
                }
            }
        }
        changed
    }

    /// Do not let a tool commit overtake the provider-start receipt.
    pub(super) fn can_drain_tools(&self) -> bool {
        self.stopped || self.started || self.terminal.is_some()
    }

    pub(super) fn is_stopped(&self) -> bool {
        self.stopped
    }

    pub(super) fn stop(&mut self, host: &mut WidgetHostNative, tab: Option<usize>) {
        self.stopped = true;
        record(
            host,
            tab,
            &self.member,
            TeamUpdate::Finished {
                outcome: TeamOutcome::Stopped,
                detail: None,
            },
        );
    }

    pub(super) fn finish(&mut self, host: &mut WidgetHostNative, tab: Option<usize>) -> bool {
        if self.stopped {
            return false;
        }
        self.poll_starts(host, tab);
        let (reason, detail) = self.terminal.take().unwrap_or_else(|| {
            (
                None,
                Some("provider session ended without a terminal receipt".into()),
            )
        });
        let outcome = match (reason, detail.is_some(), self.committed) {
            (Some(StopReason::Aborted), _, _) => TeamOutcome::Stopped,
            (Some(StopReason::EndTurn), false, 1..) => TeamOutcome::Completed,
            (_, _, 0) => TeamOutcome::Failed,
            _ => TeamOutcome::Partial,
        };
        record(
            host,
            tab,
            &self.member,
            TeamUpdate::Finished { outcome, detail },
        )
    }
}

pub(super) fn record(
    host: &mut WidgetHostNative,
    tab: Option<usize>,
    member: &TeamMember,
    update: TeamUpdate,
) -> bool {
    host.editor_state_mut()
        .chat
        .run_tab_mut(tab)
        .record_team_event(member.event(update))
}
