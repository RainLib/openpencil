//! Canvas feedback for a frame-scoped chat modification. Both hosts consume
//! the same receipts; only committed, newly inserted roots get an entrance.

use serde::{Deserialize, Serialize};

use super::*;
use crate::{walkers::find_node, NodeId};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum CanvasModifyEvent {
    Inspect { target: String },
    Committed { target: String, added: Vec<String> },
}

#[derive(Clone, Debug)]
pub struct FrameModification {
    pub(super) cursor: WriteCursor,
    pub(super) fresh: Arc<HashMap<String, u64>>,
    pending: Option<CanvasModifyEvent>,
    page: Option<String>,
}

impl EditorState {
    pub fn inspect_canvas_frame(
        &mut self,
        target: &str,
        name: String,
        color: String,
        now_ms: u64,
    ) -> bool {
        if name.is_empty()
            || !matches!(
                find_node(self.active_children(), &NodeId::new(target)),
                Some(PenNode::Frame(_))
            )
        {
            return false;
        }
        let page = self.canvas_write_page().map(str::to_owned);
        if self.canvas_writes.page != page {
            self.canvas_writes = CanvasWriteActivity {
                page: page.clone(),
                ..Default::default()
            };
        }
        self.canvas_writes.modification = Some(FrameModification {
            cursor: WriteCursor {
                mode: CursorMode::Inspect,
                name,
                color,
                from: None,
                target: target.to_owned(),
                at_ms: now_ms,
            },
            fresh: Default::default(),
            pending: None,
            page,
        });
        true
    }

    pub fn commit_canvas_modification(&mut self, target: String, added: Vec<String>, now_ms: u64) {
        let Some(source) = self.canvas_writes.modification.as_ref() else {
            return;
        };
        if source.page.as_deref() != self.canvas_write_page() {
            return;
        }
        // The browser receives the chat event and the live document on different
        // connections. Keep the receipt until its actual canvas geometry exists.
        let placed = added.last().unwrap_or(&target);
        if find_node(self.active_children(), &NodeId::new(placed)).is_none() {
            self.canvas_writes.modification.as_mut().unwrap().pending =
                Some(CanvasModifyEvent::Committed { target, added });
            return;
        }
        let feedback = self.canvas_writes.modification.as_mut().unwrap();
        feedback.cursor.from = Some(std::mem::replace(
            &mut feedback.cursor.target,
            placed.clone(),
        ));
        feedback.cursor.mode = CursorMode::Write;
        feedback.cursor.at_ms = now_ms;
        feedback.fresh = Arc::new(added.into_iter().map(|id| (id, now_ms)).collect());
        feedback.pending = None;
    }

    pub fn finish_canvas_modification(&mut self) {
        if self
            .canvas_writes
            .modification
            .as_ref()
            .is_some_and(|m| m.cursor.mode == CursorMode::Inspect && m.pending.is_none())
        {
            self.cancel_canvas_modification();
        }
    }

    pub fn cancel_canvas_modification(&mut self) {
        self.canvas_writes.modification = None;
    }

    pub fn take_canvas_modification(&mut self) -> Option<FrameModification> {
        self.canvas_writes.modification.take()
    }

    pub fn restore_synced_canvas_modification(
        &mut self,
        mut feedback: FrameModification,
        now_ms: u64,
    ) {
        if feedback.page.as_deref() != self.canvas_write_page() {
            return;
        }
        let pending = feedback.pending.take();
        let has_anchor = find_node(
            self.active_children(),
            &NodeId::new(&feedback.cursor.target),
        )
        .is_some();
        if !has_anchor && pending.is_none() {
            return;
        }
        self.canvas_writes.page = feedback.page.clone();
        self.canvas_writes.modification = Some(feedback);
        if let Some(CanvasModifyEvent::Committed { target, added }) = pending {
            self.commit_canvas_modification(target, added, now_ms);
        }
    }

    pub fn scoped_node_ids(&self, frames: &[String]) -> HashSet<String> {
        let mut ids = HashSet::new();
        for id in frames {
            if let Some(frame) = find_node(self.active_children(), &NodeId::new(id)) {
                crate::agent_reveals::collect_node_ids(frame, &mut ids);
            }
        }
        ids
    }

    pub fn scoped_inserted_roots(
        &self,
        frames: &[String],
        before: &HashSet<String>,
    ) -> Vec<String> {
        let mut fresh = Vec::new();
        for id in frames {
            if let Some(root) = find_node(self.active_children(), &NodeId::new(id)) {
                collect_new_roots(std::slice::from_ref(root), before, &mut fresh);
            }
        }
        fresh
    }
}
