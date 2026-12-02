//! Transient paint feedback for a committed external canvas write.
//!
//! Unlike the chat placement queue, an external tool call presents all its
//! inserted roots together. This state never participates in document data
//! or history, and it can run without taking ownership of a chat agent epoch.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use jian_ops_schema::node::PenNode;

use crate::{EditorCommand, EditorState, PenNodeExt};

pub const WRITE_FADE_MS: u64 = 360;
pub const WRITE_HIGHLIGHT_MS: u64 = 1_050;
pub const CURSOR_TRAVEL_MS: u64 = 340;
const CURSOR_HOLD_MS: u64 = 8_000;
const CURSOR_FADE_MS: u64 = 550;

#[derive(Clone, Debug, Default)]
pub struct CanvasWriteActivity {
    page: Option<String>,
    starts: Arc<HashMap<String, u64>>,
    cursor: Option<WriteCursor>,
}

#[derive(Clone, Debug)]
pub struct WriteCursor {
    pub name: String,
    pub color: String,
    pub from: Option<String>,
    pub target: String,
    at_ms: u64,
}

impl WriteCursor {
    pub fn travel(&self, now_ms: u64) -> f32 {
        let t = progress(self.at_ms, now_ms, CURSOR_TRAVEL_MS);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn opacity(&self, now_ms: u64) -> f32 {
        1.0 - progress(
            self.at_ms.saturating_add(CURSOR_HOLD_MS),
            now_ms,
            CURSOR_FADE_MS,
        )
    }

    fn deadline(&self, now_ms: u64) -> Option<u64> {
        let fade = self.at_ms.saturating_add(CURSOR_HOLD_MS);
        if now_ms < fade {
            Some(fade)
        } else if now_ms < fade.saturating_add(CURSOR_FADE_MS) {
            Some(
                now_ms
                    .saturating_add(16)
                    .min(fade.saturating_add(CURSOR_FADE_MS)),
            )
        } else {
            None
        }
    }
}

impl CanvasWriteActivity {
    fn record(
        &mut self,
        page: Option<String>,
        ids: Vec<String>,
        name: String,
        color: String,
        now_ms: u64,
    ) {
        let Some(target) = ids.last().cloned() else {
            return;
        };
        if self.page != page {
            *self = Self {
                page,
                ..Self::default()
            };
        }
        let starts = Arc::make_mut(&mut self.starts);
        starts.retain(|_, start| now_ms.saturating_sub(*start) < WRITE_HIGHLIGHT_MS);
        starts.extend(ids.into_iter().map(|id| (id, now_ms)));
        let from = self
            .cursor
            .as_ref()
            .filter(|cursor| cursor.name == name && cursor.opacity(now_ms) > 0.0)
            .map(|cursor| cursor.target.clone());
        self.cursor = Some(WriteCursor {
            name,
            color,
            from,
            target,
            at_ms: now_ms,
        });
    }

    pub fn highlight_progress(&self, id: &str, now_ms: u64) -> Option<f32> {
        let t = progress(*self.starts.get(id)?, now_ms, WRITE_HIGHLIGHT_MS);
        (t < 1.0).then_some(t)
    }

    pub fn content_opacity(&self, id: &str, now_ms: u64) -> f32 {
        self.starts.get(id).map_or(1.0, |start| {
            let t = progress(*start, now_ms, WRITE_FADE_MS);
            1.0 - (1.0 - t).powi(2)
        })
    }

    pub fn cursor(&self, now_ms: u64) -> Option<&WriteCursor> {
        self.cursor
            .as_ref()
            .filter(|cursor| cursor.opacity(now_ms) > 0.0)
    }

    pub fn deadline_ms(&self, now_ms: u64) -> Option<u64> {
        // The latest write is newer than every other draw, so its own
        // highlight window covers all earlier unfinished highlights.
        let cursor = self.cursor.as_ref()?;
        let settle = cursor.at_ms.saturating_add(WRITE_HIGHLIGHT_MS);
        if now_ms < settle {
            Some(now_ms.saturating_add(16).min(settle))
        } else {
            cursor.deadline(now_ms)
        }
    }
}

fn progress(start: u64, now: u64, duration: u64) -> f32 {
    (now.saturating_sub(start) as f32 / duration as f32).min(1.0)
}

impl EditorState {
    /// Give each committed agent add operation a single undo boundary,
    /// including raw insert commands that only bump the revision.
    pub fn apply_canvas_authoring_command(&mut self, command: EditorCommand) -> bool {
        if can_add_canvas_content(&command) {
            self.with_history_group(|state| state.apply(command))
        } else {
            self.apply(command)
        }
    }

    fn canvas_write_page(&self) -> Option<&str> {
        let pages = self.doc.pages.as_deref()?;
        pages
            .get(self.ui.active_page_index.min(pages.len().saturating_sub(1)))
            .map(|page| page.id.as_str())
    }

    pub fn canvas_write_activity(&self) -> Option<&CanvasWriteActivity> {
        (self.canvas_writes.page.as_deref() == self.canvas_write_page()
            && self.canvas_writes.cursor.is_some())
        .then_some(&self.canvas_writes)
    }

    pub fn record_canvas_write(
        &mut self,
        before: &HashSet<String>,
        name: String,
        color: String,
        now_ms: u64,
    ) {
        let mut added = Vec::new();
        collect_new_roots(self.active_children(), before, &mut added);
        let page = self.canvas_write_page().map(str::to_owned);
        self.canvas_writes.record(page, added, name, color, now_ms);
    }
}

fn collect_new_roots(nodes: &[PenNode], before: &HashSet<String>, added: &mut Vec<String>) {
    for node in nodes {
        if !before.contains(node.id_str()) {
            // Compositing the parent fades the entire new subtree once.
            added.push(node.id_str().to_owned());
        } else if let Some(children) = node.children() {
            collect_new_roots(children, before, added);
        }
    }
}

/// Classify commands before apply so property-only writes do not take a
/// whole-tree snapshot. Only a successful active-page insert records feedback.
pub fn can_add_canvas_content(command: &EditorCommand) -> bool {
    match command {
        EditorCommand::InsertNode { .. }
        | EditorCommand::BatchInsert { .. }
        | EditorCommand::InsertSubtree { .. }
        | EditorCommand::InsertAuthoredSubtree { .. }
        | EditorCommand::InsertAuthoredSubtreePreservingRoots { .. }
        | EditorCommand::CopyNode { .. }
        | EditorCommand::ReplaceNode { .. }
        | EditorCommand::ReplaceSubtree { .. }
        | EditorCommand::DuplicateSelected { .. }
        | EditorCommand::PasteClipboard { .. } => true,
        EditorCommand::Batch { commands } => commands.iter().any(can_add_canvas_content),
        _ => false,
    }
}

#[cfg(test)]
#[path = "canvas_write_activity_tests.rs"]
mod tests;
