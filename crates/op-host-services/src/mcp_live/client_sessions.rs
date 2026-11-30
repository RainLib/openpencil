//! Per-client display attribution for the native MCP transport. This table
//! has no role in admission, permissions, document routing or tool profiles.

use std::collections::{hash_map::RandomState, VecDeque};
use std::hash::BuildHasher;
use std::sync::Arc;

const CAPACITY: usize = 128;

#[derive(Default)]
pub(super) struct ClientSessions {
    ids: RandomState,
    next: u64,
    entries: VecDeque<(String, Option<Arc<str>>)>,
}

impl ClientSessions {
    pub(super) fn insert(&mut self, name: Option<String>) -> String {
        let id = format!("op-{:016x}-{:x}", self.ids.hash_one(self.next), self.next);
        self.next = self.next.wrapping_add(1);
        let name = name
            .map(|name| {
                name.chars()
                    .filter(|c| !c.is_control())
                    .take(60)
                    .collect::<String>()
            })
            .filter(|name| !name.trim().is_empty())
            .map(Arc::from);
        if self.entries.len() == CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back((id.clone(), name));
        id
    }

    pub(super) fn name(&self, id: &str) -> Option<Arc<str>> {
        self.entries.iter().find(|(key, _)| key == id)?.1.clone()
    }

    pub(super) fn contains(&self, id: &str) -> bool {
        self.entries.iter().any(|(key, _)| key == id)
    }

    pub(super) fn remove(&mut self, id: &str) -> bool {
        let Some(at) = self.entries.iter().position(|(key, _)| key == id) else {
            return false;
        };
        self.entries.remove(at);
        true
    }
}

#[cfg(test)]
#[path = "client_sessions_tests.rs"]
mod tests;
