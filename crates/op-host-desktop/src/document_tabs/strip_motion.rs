//! Window-only motion. The gesture and its measured slots outlive the canvas
//! mount and never enter a project's saved document or undo history.

use super::DocumentTabId;
use jian_core::action::services::Easing;
use jian_core::motion::{ease, TimedTransition};
use op_editor_core::editor_ui_state::document_tabs::{
    DocumentTabDragPreview, DocumentTabPresentation,
};
use op_editor_ui::widgets::top_bar::DocumentTabDrag;

const DURATION_MS: u64 = 150;
const EASE_OUT: Easing = Easing::CubicBezier(0.0, 0.0, 0.2, 1.0);

#[derive(Clone, Copy, Default)]
struct Offset {
    from: f32,
    to: f32,
    clock: Option<TimedTransition>,
}

impl Offset {
    fn at(self, now: u64) -> f32 {
        match self.clock {
            Some(clock) if now <= clock.started_at_ms() => self.from,
            Some(clock) if clock.is_active(now) => {
                self.from + (self.to - self.from) * ease(EASE_OUT, clock.linear_t(now))
            }
            _ => self.to,
        }
    }

    fn retarget(&mut self, to: f32, now: u64, immediate: bool) {
        if immediate {
            *self = Self {
                from: to,
                to,
                clock: None,
            };
        } else if to != self.to {
            let from = self.at(now);
            let clock = (from != to).then(|| TimedTransition::new(now, DURATION_MS));
            *self = Self { from, to, clock };
        }
    }
}

pub(super) struct TabStripInteraction {
    pub(super) layout: DocumentTabDrag,
    pub(super) window_width: f32,
    pub(super) preview: Option<DocumentTabDragPreview>,
    settle_at: Option<u64>,
    offsets: Vec<(DocumentTabId, Offset)>,
}

impl TabStripInteraction {
    pub(super) fn new(layout: DocumentTabDrag, window_width: f32) -> Self {
        Self {
            layout,
            window_width,
            preview: None,
            settle_at: None,
            offsets: Vec::new(),
        }
    }

    pub(super) fn accepted(&self) -> bool {
        self.settle_at.is_some()
    }

    pub(super) fn track_pointer(&mut self, x: f32, scroll: f32, now: u64, reduced: bool) {
        if let Some(preview) = self.layout.update(x, scroll) {
            if self.preview != Some(preview) {
                self.preview = Some(preview);
                self.retarget(preview, now, reduced);
            }
        }
    }

    pub(super) fn accept(&mut self, now: u64, reduced: bool) {
        if let Some(preview) = self.preview {
            self.settle_at = Some(if reduced {
                now
            } else {
                now.saturating_add(DURATION_MS)
            });
            self.retarget(preview, now, reduced);
        }
    }

    pub(super) fn settle_due(&self, now: u64, reduced: bool) -> bool {
        self.settle_at.is_some_and(|end| reduced || now >= end)
    }

    fn retarget(&mut self, preview: DocumentTabDragPreview, now: u64, reduced: bool) {
        let pointer_held = !self.accepted();
        if self.offsets.is_empty() {
            self.offsets.extend(
                self.layout
                    .target_offsets(preview.target_index)
                    .map(|(id, _)| (id, Offset::default())),
            );
        }
        for ((_, offset), (id, target)) in self
            .offsets
            .iter_mut()
            .zip(self.layout.target_offsets(preview.target_index))
        {
            let follows_pointer = pointer_held && id == preview.id;
            let to = if follows_pointer {
                preview.delta_x
            } else {
                target
            };
            offset.retarget(to, now, follows_pointer || reduced);
        }
    }

    pub(super) fn presentation(
        &mut self,
        now: u64,
        reduced: bool,
    ) -> Option<DocumentTabPresentation> {
        let preview = self.preview?;
        let pointer_held = !self.accepted();
        Some(DocumentTabPresentation {
            floating: preview.id,
            pointer_held,
            offsets: self
                .offsets
                .iter_mut()
                .filter_map(|(id, offset)| {
                    if reduced {
                        offset.retarget(offset.to, now, true);
                    }
                    let value = offset.at(now);
                    (value != 0.0).then_some((*id, value))
                })
                .collect(),
        })
    }

    pub(super) fn next_deadline_ms(&self, now: u64) -> Option<u64> {
        self.offsets
            .iter()
            .filter_map(|(_, offset)| offset.clock?.next_deadline_ms(now))
            .chain(self.settle_at)
            .min()
    }
}
