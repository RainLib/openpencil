//! Millisecond envelopes for top-bar tooltips. This state describes paint;
//! it never starts a host timer or advances the presentation clock.

use super::editor_chrome_motion::bezier;
use crate::TopBarButton;

pub const DWELL_MS: u64 = 530;
pub const FADE_MS: u64 = 150;
const WARM_MS: u64 = 400;
const FRAME_MS: u64 = 16;

#[derive(Clone, Copy, Debug)]
struct Exit {
    button: TopBarButton,
    opacity: f32,
    at: u64,
    duration: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TopBarTipMotion {
    immediate: bool,
    warm_until: u64,
    exit: Option<Exit>,
}

fn ease(now: u64, start: u64, duration: u64) -> f32 {
    let t = now.saturating_sub(start) as f32 / duration as f32;
    bezier(t, 0.4, 0.0, 0.2, 1.0)
}

impl TopBarTipMotion {
    pub fn reveal_at(self, since: u64) -> u64 {
        if self.immediate {
            since
        } else {
            since.saturating_add(DWELL_MS)
        }
    }

    pub fn opening(self, since: u64, now: u64, reduced: bool) -> f32 {
        let start = self.reveal_at(since);
        if now < start {
            0.0
        } else if self.immediate || reduced {
            1.0
        } else {
            ease(now, start, FADE_MS)
        }
    }

    pub fn leaving(self, now: u64, reduced: bool) -> Option<(TopBarButton, f32)> {
        let exit = self.exit.filter(|_| !reduced)?;
        let alpha = exit.opacity * (1.0 - ease(now, exit.at, exit.duration));
        (alpha > 0.0).then_some((exit.button, alpha))
    }

    pub(super) fn retarget(
        &mut self,
        prev: Option<TopBarButton>,
        since: Option<u64>,
        next: Option<TopBarButton>,
        now: u64,
        reduced: bool,
    ) {
        if let Some((button, since)) = prev.zip(since) {
            let alpha = self.opening(since, now, reduced);
            if alpha > 0.0 {
                self.warm_until = now.saturating_add(WARM_MS);
                self.exit = (!reduced).then_some(Exit {
                    button,
                    opacity: alpha,
                    at: now,
                    duration: ((FADE_MS as f32 * alpha).round() as u64).max(1),
                });
            }
        }
        if self.exit.is_some_and(|exit| Some(exit.button) == next) {
            self.exit = None;
        }
        self.immediate = next.is_some() && now < self.warm_until;
    }

    /// Keep a final clear/full-strength paint owed until the host actually
    /// paints it, including a native WaitUntil wake which advances its clock
    /// before deciding to redraw.
    pub fn frame_deadline(
        self,
        since: Option<u64>,
        now: u64,
        last_paint: u64,
        reduced: bool,
    ) -> Option<u64> {
        if reduced {
            return None;
        }
        let entry = since
            .map(|since| self.reveal_at(since))
            .filter(|&start| !self.immediate && now >= start);
        entry
            .into_iter()
            .map(|start| start.saturating_add(FADE_MS))
            .chain(self.exit.map(|exit| exit.at.saturating_add(exit.duration)))
            .filter(|&end| last_paint < end)
            .map(|end| {
                end.max(now.saturating_add(1))
                    .min(now.saturating_add(FRAME_MS))
            })
            .min()
    }

    pub(super) fn finish_painted(&mut self, now: u64, reduced: bool) {
        if reduced
            || self
                .exit
                .is_some_and(|exit| now >= exit.at.saturating_add(exit.duration))
        {
            self.exit = None;
        }
    }
}
