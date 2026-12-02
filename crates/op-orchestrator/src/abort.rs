//! Run and worker cancellation. Cancelling a member does not signal siblings.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use op_editor_core::agent_team::TeamMemberId;
use tokio::sync::Notify;

#[derive(Debug, Default)]
struct Signal {
    flag: Arc<AtomicBool>,
    wake: Notify,
    children: Mutex<Vec<Weak<Signal>>>,
}

impl Signal {
    fn set(&self) {
        self.flag.store(true, Ordering::SeqCst);
        self.wake.notify_waiters();
        let children = {
            let mut children = self
                .children
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            std::mem::take(&mut *children)
        };
        for child in children.into_iter().filter_map(|child| child.upgrade()) {
            child.set();
        }
    }
}

/// A cloneable cancellation flag. The provider gets the same leaf atomic the
/// orchestrator checks. Cancelling a whole turn walks its member tree.
#[derive(Debug, Clone, Default)]
pub struct AbortFlag {
    signal: Arc<Signal>,
    members: Arc<Mutex<HashMap<TeamMemberId, Weak<Signal>>>>,
}

impl AbortFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self) {
        self.signal.set();
    }

    pub fn is_set(&self) -> bool {
        self.signal.flag.load(Ordering::SeqCst)
    }

    pub fn shared_atomic(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.signal.flag)
    }

    /// Wakes a worker that is waiting for a slot or a silent provider, even
    /// when that provider has not emitted a chunk to trigger a poll.
    pub(crate) async fn cancelled(&self) {
        let notified = self.signal.wake.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if !self.is_set() {
            notified.await;
        }
    }

    pub(crate) fn register_member(&self, member: &TeamMemberId) -> MemberAbort {
        let signal = Arc::new(Signal::default());
        {
            let mut children = self
                .signal
                .children
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            children.retain(|existing| existing.strong_count() != 0);
            children.push(Arc::downgrade(&signal));
            if self.is_set() {
                signal.set();
            }
        }
        self.members
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(member.clone(), Arc::downgrade(&signal));
        MemberAbort {
            flag: Self {
                signal,
                members: Arc::clone(&self.members),
            },
            member: member.clone(),
        }
    }

    /// Request a stop only for an active, registered member of this turn.
    /// The caller uses the terminal lifecycle event to confirm settlement.
    pub fn stop_member(&self, member: &TeamMemberId) -> bool {
        let signal = self
            .members
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(member)
            .and_then(Weak::upgrade);
        if let Some(signal) = signal {
            signal.set();
            return true;
        }
        false
    }
}

pub(crate) struct MemberAbort {
    pub flag: AbortFlag,
    member: TeamMemberId,
}

impl MemberAbort {
    pub fn close(&self) {
        self.flag
            .members
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.member);
    }
}

impl Drop for MemberAbort {
    fn drop(&mut self) {
        self.close();
        self.flag.set();
    }
}
