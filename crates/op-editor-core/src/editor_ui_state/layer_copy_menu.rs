//! Transient state of the Layers-only Copy as disclosure.

use super::{Transition, MENU_DURATION_MS};
use crate::NodeId;

const HOVER_OPEN_MS: u64 = 100;
const HOVER_CLOSE_MS: u64 = 40;

/// Two output pixels per document unit, independent of viewport zoom or DPR.
pub const LAYER_PNG_COPY_SCALE: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAsFormat {
    Html,
    Tailwind,
    Json,
    Png,
    Svg,
}

/// The native clipboard adapter acknowledges this only after writing it.
#[derive(Debug, Clone)]
pub struct PendingLayerTextCopy {
    pub format: CopyAsFormat,
    pub text: String,
    pub epoch: u64,
}

/// A deferred native delivery must not export a different page or document.
#[derive(Clone, Debug)]
pub struct PendingLayerPngCopy {
    pub id: NodeId,
    pub epoch: u64,
    pub revision: u64,
    pub page: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyAsPointer {
    #[default]
    Outside,
    Opener,
    Crossing,
    Child,
    Item(CopyAsFormat),
}

#[derive(Clone, Debug, Default)]
pub struct CopyAsMenu {
    pub open: bool,
    /// Availability of both HTML formats from the last drawn scene.
    pub html_available: bool,
    pub item_focused: Option<CopyAsFormat>,
    track: Option<Transition>,
    pending_open: Option<u64>,
    pending_close: Option<u64>,
    pointer: CopyAsPointer,
}

impl CopyAsMenu {
    pub fn shown(&self) -> bool {
        self.open || self.track.is_some()
    }

    pub fn amount(&self, now: u64, reduced: bool) -> f32 {
        self.track
            .map_or(if self.open { 1.0 } else { 0.0 }, |track| {
                track.amount(now, reduced)
            })
    }

    pub fn open(&mut self, now: u64, reduced: bool, focus_item: Option<CopyAsFormat>) {
        self.pending_open = None;
        self.pending_close = None;
        if !self.open {
            let from = self.amount(now, reduced);
            self.track = (!reduced).then_some(Transition {
                started: now,
                from,
                to: 1.0,
            });
            self.open = true;
        }
        self.item_focused = focus_item;
    }

    pub fn close(&mut self, now: u64, reduced: bool) -> bool {
        self.pending_open = None;
        self.pending_close = None;
        self.item_focused = None;
        if !self.open {
            return false;
        }
        let from = self.amount(now, reduced);
        self.open = false;
        self.track = (!reduced && from > 0.0).then_some(Transition {
            started: now,
            from,
            to: 0.0,
        });
        true
    }

    pub fn pointer(&mut self, target: CopyAsPointer, now: u64) -> bool {
        let focus_changed = self.open
            && match target {
                CopyAsPointer::Opener => self.item_focused.take().is_some(),
                CopyAsPointer::Item(format) => self.item_focused.replace(format) != Some(format),
                _ => false,
            };
        if self.pointer == target {
            return focus_changed;
        }
        self.pointer = target;
        if target != CopyAsPointer::Opener {
            self.pending_open = None;
        }
        if target != CopyAsPointer::Outside {
            self.pending_close = None;
        }
        match target {
            CopyAsPointer::Opener if !self.open => {
                self.pending_open = Some(now.saturating_add(HOVER_OPEN_MS));
            }
            CopyAsPointer::Outside if self.open => {
                self.pending_close = Some(now.saturating_add(HOVER_CLOSE_MS));
            }
            _ => {}
        }
        true
    }

    pub(super) fn tick(&mut self, now: u64, reduced: bool) -> bool {
        if self.pending_open.is_some_and(|deadline| deadline <= now) {
            self.open(now, reduced, None);
        }
        let hovered_out =
            self.pending_close.is_some_and(|deadline| deadline <= now) && self.close(now, reduced);
        if self.track.is_some_and(|track| reduced || track.done(now)) {
            self.track = None;
        }
        hovered_out
    }

    pub(super) fn deadline(&self, now: u64) -> Option<u64> {
        self.pending_open
            .into_iter()
            .chain(self.pending_close)
            .chain(self.track.map(|track| {
                track
                    .started
                    .saturating_add(MENU_DURATION_MS)
                    .min(now.saturating_add(16))
            }))
            .map(|deadline| deadline.max(now.saturating_add(1)))
            .min()
    }
}
