//! The [`DocSink`] a web design turn draws through: every command commits to
//! the daemon's document under the shutdown barrier and the collaboration
//! gate, bumps the version and broadcasts the SSE tick, so the boards reach
//! the browser through the ordinary live-sync pull.
//!
//! Split out of `web_chat_standard.rs` to keep that module under the
//! 800-line cap; the single-design and the variants routes both use it.

use std::sync::Mutex;

use op_editor_core::{EditorCommand, EditorState};
use op_orchestrator::{AbortFlag, DocSink};

use super::admit_document_write;
use crate::web_canvas_server::{SseHub, WebCanvasState, WriteBarrier};

pub(super) struct WebDesignDocSink<'a> {
    state: &'a Mutex<WebCanvasState>,
    hub: &'a SseHub,
    write_barrier: Option<&'a WriteBarrier>,
    mirror: EditorState,
}

impl<'a> WebDesignDocSink<'a> {
    pub(super) fn new(
        state: &'a Mutex<WebCanvasState>,
        hub: &'a SseHub,
        write_barrier: Option<&'a WriteBarrier>,
        mirror: EditorState,
    ) -> Self {
        Self {
            state,
            hub,
            write_barrier,
            mirror,
        }
    }
    fn apply_with_fence(&mut self, cmd: EditorCommand, abort: Option<&AbortFlag>) -> bool {
        let Ok(_write_pass) = admit_document_write(self.write_barrier) else {
            return false;
        };
        let (applied, tick, snapshot) = {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if abort.is_some_and(AbortFlag::is_set) {
                return false;
            }
            let applied = guard
                .apply_gated(cmd, op_editor_core::CollabEditSource::Ai)
                .unwrap_or(false);
            let tick = if applied {
                crate::design_session::fit_design_viewport_to_content(
                    &mut guard.editor,
                    1440.0,
                    900.0,
                );
                guard.version += 1;
                Some(guard.sse_tick())
            } else {
                None
            };
            (applied, tick, guard.editor.clone())
        };
        self.mirror = snapshot;
        if let Some(tick) = tick {
            self.hub.broadcast(tick);
        }
        applied
    }
}

impl DocSink for WebDesignDocSink<'_> {
    fn state(&self) -> &EditorState {
        &self.mirror
    }

    fn apply(&mut self, cmd: EditorCommand) -> bool {
        self.apply_with_fence(cmd, None)
    }

    fn apply_if_running(&mut self, cmd: EditorCommand, abort: &AbortFlag) -> bool {
        self.apply_with_fence(cmd, Some(abort))
    }

    fn begin_undo_batch(&mut self) {}

    fn end_undo_batch(&mut self) {}
}
