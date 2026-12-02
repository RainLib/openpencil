//! Transient, screen-space camera for the editor/Deck boundary. Independent
//! of Fit/100%, the authored preview timeline and the persisted editor view.

use crate::{EditorState, Viewport};

// R37 wide/narrow public entry and Escape fits. The capture offset is not a
// delay in the implementation. The context mask settles well before entry.
const ENTER_MS: u64 = 445;
const EXIT_MS: u64 = 395;
const MASK_MS: u64 = 130;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckCameraHandoff {
    from: Viewport,
    target: Option<Viewport>,
    started_ms: u64,
    segment_ms: u64,
    end_ms: u64,
    editor: Option<EditorPose>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct EditorPose {
    viewport: Viewport,
    document: u64,
    revision: u64,
    page: usize,
}

impl EditorPose {
    fn read(state: &EditorState) -> Self {
        Self {
            viewport: state.viewport,
            document: state.document_generation(),
            revision: state.document_revision(),
            page: state.ui.active_page_index,
        }
    }
}

impl DeckCameraHandoff {
    pub fn enter(from: Viewport, now_ms: u64) -> Self {
        Self::new(from, now_ms, ENTER_MS, None)
    }

    pub fn return_to_editor(from: Viewport, now_ms: u64, state: &EditorState) -> Self {
        Self::new(from, now_ms, EXIT_MS, Some(EditorPose::read(state)))
    }

    fn new(from: Viewport, now_ms: u64, duration_ms: u64, editor: Option<EditorPose>) -> Self {
        Self {
            from,
            target: None,
            started_ms: now_ms,
            segment_ms: now_ms,
            end_ms: now_ms.saturating_add(duration_ms),
            editor,
        }
    }

    pub fn is_returning(self) -> bool {
        self.editor.is_some()
    }

    pub fn matches_editor(self, state: &EditorState) -> bool {
        self.editor == Some(EditorPose::read(state))
    }

    pub fn is_finished(self, now_ms: u64) -> bool {
        now_ms >= self.end_ms
    }

    /// A late platform wake still owes a terminal paint. The host retires
    /// this deadline in paint, not when an input or clock sample arrives.
    pub fn deadline(self, now_ms: u64) -> u64 {
        now_ms.saturating_add(16).min(self.end_ms)
    }

    /// Resize changes the real endpoint. Start its remaining leg from the
    /// running camera, without restarting the mask or jumping to old Fit.
    pub fn retarget(&mut self, target: Viewport, now_ms: u64) {
        if let Some(previous) = self.target {
            if previous != target {
                self.from = self.sample(previous, now_ms);
                self.segment_ms = now_ms;
            }
        }
        self.target = Some(target);
    }

    pub fn sample(self, target: Viewport, now_ms: u64) -> Viewport {
        if self.is_finished(now_ms) {
            return target;
        }
        if now_ms <= self.segment_ms {
            return self.from;
        }
        let t = (now_ms - self.segment_ms) as f32 / (self.end_ms - self.segment_ms) as f32;
        let progress = 1.0 - remaining(t);
        let mix = |a, b| a + (b - a) * progress;
        Viewport {
            pan_x: mix(self.from.pan_x, target.pan_x),
            pan_y: mix(self.from.pan_y, target.pan_y),
            zoom: mix(self.from.zoom, target.zoom),
        }
    }

    pub fn current(self, fallback: Viewport, now_ms: u64) -> Viewport {
        self.sample(self.target.unwrap_or(fallback), now_ms)
    }

    /// Context (siblings on the same plane), not the active slide, fades
    /// under the stage background during entry.
    pub fn context_opacity(self, now_ms: u64) -> f32 {
        let t = now_ms.saturating_sub(self.started_ms).min(MASK_MS) as f32 / MASK_MS as f32;
        remaining(t)
    }
}

fn remaining(t: f32) -> f32 {
    let q = 1.0 - t;
    let squared = q * q;
    squared * squared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retarget_is_continuous_and_does_not_restart_context_or_terminal_wake() {
        let a = Viewport::IDENTITY;
        let b = Viewport {
            pan_x: 470.0,
            pan_y: 100.0,
            zoom: 1.9,
        };
        let c = Viewport {
            pan_x: -42.0,
            pan_y: 389.0,
            zoom: 1.16,
        };
        let mut handoff = DeckCameraHandoff::enter(a, 1_000);
        handoff.retarget(b, 1_000);
        let running = handoff.sample(b, 1_100);
        assert!(a.zoom < running.zoom && running.zoom < b.zoom);
        let mask = handoff.context_opacity(1_100);
        assert!(mask > 0.0 && mask < 0.1);
        handoff.retarget(c, 1_100);
        assert_eq!(handoff.sample(c, 1_100), running);
        assert_eq!(handoff.context_opacity(1_100), mask);
        assert_eq!(handoff.context_opacity(1_130), 0.0);
        assert_eq!(handoff.sample(c, 1_445), c);
        assert_eq!(handoff.deadline(1_470), 1_445);
    }
}
