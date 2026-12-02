//! An editor camera owned by a completed Slides click, not by Play or
//! the document timeline. Only a frame can publish a new camera pose.

use crate::render_backend::Rect;
use crate::{EditorState, LeftPanelTab, NodeId, Viewport};

// Approximation from R73's composited row-fit curves. The clock starts
// on the first real paint, which presents the changed selection at the
// existing camera. A later frame can advance the actual transform.
const FIT_MS: u64 = 225;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    AwaitPaint,
    Moving {
        start: u64,
        end: u64,
        published_motion: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goal {
    Click { reselect: bool },
    Unreserved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideEscape {
    /// The earlier pose is still on screen. End the unstarted switch.
    KeepPose,
    /// Keep interpolating from the painted pose toward the exposed band.
    Reveal,
    /// The fit already ended (or motion is now reduced). Clear normally.
    Settle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlideCamera {
    board: NodeId,
    page: usize,
    generation: u64,
    revision: u64,
    size: (f32, f32),
    pub row: usize,
    pub bounds: Rect,
    from: Viewport,
    target: Viewport,
    last: Viewport,
    phase: Phase,
    goal: Goal,
}

impl SlideCamera {
    pub fn begin(
        state: &EditorState,
        board: NodeId,
        row: usize,
        size: (f32, f32),
        bounds: Rect,
        target: Viewport,
        reselect: bool,
    ) -> Option<Self> {
        let from = state.viewport;
        (from != target).then(|| Self {
            board,
            page: state.ui.active_page_index,
            generation: state.document_generation(),
            revision: state.document_revision(),
            size,
            row,
            bounds,
            from,
            target,
            last: from,
            phase: Phase::AwaitPaint,
            goal: Goal::Click { reselect },
        })
    }

    /// The track cannot reclaim the viewport from a manual edit or a
    /// different document/page/selection, even if a frame was already queued.
    pub fn owns(&self, state: &EditorState, size: (f32, f32)) -> bool {
        state.editor_ui.sidebar_open
            && state.editor_ui.slides_panel.tab == LeftPanelTab::Slides
            && self.size == size
            && self.generation == state.document_generation()
            && self.revision == state.document_revision()
            && self.page == state.ui.active_page_index
            && self.last == state.viewport
            && match self.goal {
                Goal::Click { .. } => {
                    state.selection.set.as_slice() == std::slice::from_ref(&self.board)
                }
                Goal::Unreserved => state.selection.is_empty(),
            }
    }

    pub fn deadline(&self, now: u64) -> u64 {
        match self.phase {
            Phase::AwaitPaint => now.saturating_add(16),
            Phase::Moving { end, .. } => end.min(now.saturating_add(16)).max(now.saturating_add(1)),
        }
    }

    pub fn escape(&self, now: u64, reduced: bool) -> Option<SlideEscape> {
        let Goal::Click { reselect } = self.goal else {
            return None;
        };
        if reduced || matches!(self.phase, Phase::Moving { end, .. } if now >= end) {
            return Some(SlideEscape::Settle);
        }
        Some(
            if reselect
                || matches!(
                    self.phase,
                    Phase::Moving {
                        published_motion: true,
                        ..
                    }
                )
            {
                SlideEscape::Reveal
            } else {
                SlideEscape::KeepPose
            },
        )
    }

    pub fn target(&self) -> Viewport {
        self.target
    }

    /// A clear during a fit retargets its remaining leg. It does not start
    /// a new full-length animation or replay the previous camera phase.
    pub fn reveal(&mut self, target: Viewport, now: u64) {
        self.goal = Goal::Unreserved;
        self.from = self.last;
        self.target = target;
        if let Phase::Moving { end, .. } = self.phase {
            self.phase = Phase::Moving {
                start: now,
                end,
                published_motion: false,
            };
        }
    }

    /// The returned flag means the precise terminal pose has been sampled.
    pub fn paint(&mut self, now: u64, reduced: bool) -> (Viewport, bool) {
        if reduced || self.from == self.target {
            return (self.target, true);
        }
        let (value, finished) = match &mut self.phase {
            Phase::AwaitPaint => {
                self.phase = Phase::Moving {
                    start: now,
                    end: now.saturating_add(FIT_MS),
                    published_motion: false,
                };
                (self.from, false)
            }
            Phase::Moving {
                start,
                end,
                published_motion,
            } => {
                if now >= *end {
                    (self.target, true)
                } else {
                    let remaining = (*end - now) as f32 / end.saturating_sub(*start).max(1) as f32;
                    let eased = 1.0 - remaining.clamp(0.0, 1.0).powi(3);
                    let mix = |a, b| a + (b - a) * eased;
                    let next = Viewport {
                        pan_x: mix(self.from.pan_x, self.target.pan_x),
                        pan_y: mix(self.from.pan_y, self.target.pan_y),
                        zoom: mix(self.from.zoom, self.target.zoom),
                    };
                    *published_motion |= next != self.from;
                    (next, false)
                }
            }
        };
        self.last = value;
        (value, finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(reselect: bool) -> SlideCamera {
        let state = EditorState::new();
        SlideCamera::begin(
            &state,
            NodeId::new("slide"),
            1,
            (820.0, 900.0),
            Rect::xywh(0.0, 0.0, 500.0, 260.0),
            Viewport {
                zoom: 1.5,
                pan_x: 40.0,
                pan_y: 60.0,
            },
            reselect,
        )
        .unwrap()
    }

    #[test]
    fn escape_reveals_only_a_reselect_or_motion_already_sampled() {
        let mut switched = track(false);
        assert_eq!(switched.escape(1_000, false), Some(SlideEscape::KeepPose));
        assert_eq!(switched.paint(1_000, false), (Viewport::IDENTITY, false));
        assert_eq!(switched.escape(1_016, false), Some(SlideEscape::KeepPose));
        let (painted, false) = switched.paint(1_016, false) else {
            panic!("truncated motion");
        };
        assert_ne!(painted, Viewport::IDENTITY);
        assert_eq!(switched.escape(1_017, false), Some(SlideEscape::Reveal));
        assert_eq!(switched.escape(1_225, false), Some(SlideEscape::Settle));
        assert_eq!(track(true).escape(200, false), Some(SlideEscape::Reveal));
    }

    #[test]
    fn a_retarget_keeps_its_last_painted_pose_and_original_endpoint_time() {
        let mut track = track(false);
        track.paint(1_000, false);
        let (from, _) = track.paint(1_090, false);
        let full = Viewport {
            zoom: 2.2,
            pan_x: 71.0,
            pan_y: 82.0,
        };
        track.reveal(full, 1_098);
        assert_eq!(track.paint(1_098, false), (from, false));
        assert!(track.paint(1_124, false).0.zoom > from.zoom);
        assert_eq!(track.escape(1_124, false), None);
        assert_eq!(track.paint(1_225, false), (full, true));
    }
}
