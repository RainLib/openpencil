//! Timing of the Layers clipboard-success stack. Only platform write
//! receipts enter this state, never menu activation or serialization.

use super::{editor_chrome_motion::bezier, editor_menus::CopyAsFormat};

const TRANSITION: u64 = 400;
const LIFETIME: u64 = 4_000;
// The source removes the trailing node halfway through its 400 ms CSS exit.
const EXIT_VISIBLE: u64 = 200;
const MAX_VISIBLE: usize = 3;

#[derive(Clone, Copy, Debug)]
struct Track {
    from: f32,
    at: u64,
}

impl Track {
    fn sample(self, target: f32, now: u64, reduced: bool) -> f32 {
        let t = now.saturating_sub(self.at);
        if reduced || t >= TRANSITION {
            target
        } else {
            self.from + (target - self.from) * ease(t)
        }
    }

    fn moving(self, target: f32, now: u64, reduced: bool) -> bool {
        !reduced && self.from != target && now.saturating_sub(self.at) < TRANSITION
    }
}

fn ease(elapsed: u64) -> f32 {
    bezier(
        (elapsed as f32 / TRANSITION as f32).clamp(0.0, 1.0),
        0.25,
        0.1,
        0.25,
        1.0,
    )
}

#[derive(Clone, Copy, Debug)]
struct Notice {
    id: u64,
    format: CopyAsFormat,
    born: u64,
    expires: u64,
    depth: Track,
}

#[derive(Clone, Copy, Debug)]
pub struct CopyFeedbackFrame {
    pub id: u64,
    pub format: CopyAsFormat,
    pub alpha: f32,
    pub depth: f32,
    pub expanded: f32,
}

#[derive(Clone, Debug, Default)]
pub struct CopyFeedback {
    notices: Vec<Notice>,
    next_id: u64,
    hovered_at: Option<u64>,
    expansion: Option<Track>,
}

impl CopyFeedback {
    pub fn confirm(&mut self, format: CopyAsFormat, now: u64, reduced: bool) {
        self.tick(now, reduced);
        for (index, notice) in self.notices.iter_mut().enumerate() {
            notice.depth = Track {
                from: notice.depth.sample(index as f32, now, reduced),
                at: now,
            };
        }
        self.next_id = self.next_id.wrapping_add(1);
        self.notices.insert(
            0,
            Notice {
                id: self.next_id,
                format,
                born: now,
                expires: now.saturating_add(LIFETIME),
                depth: Track { from: 0.0, at: now },
            },
        );
        self.notices.truncate(MAX_VISIBLE);
    }

    fn expansion_target(&self) -> f32 {
        if self.hovered_at.is_some() {
            1.0
        } else {
            0.0
        }
    }

    fn expansion(&self, now: u64, reduced: bool) -> f32 {
        let target = self.expansion_target();
        self.expansion
            .map_or(target, |motion| motion.sample(target, now, reduced))
    }

    pub fn hover(&mut self, on: bool, now: u64, reduced: bool) -> bool {
        if self.notices.is_empty() || on == self.hovered_at.is_some() {
            return false;
        }
        let from = self.expansion(now, reduced);
        if on {
            self.hovered_at = Some(now);
        } else if let Some(start) = self.hovered_at.take() {
            for n in &mut self.notices {
                if n.expires > start {
                    n.expires = n
                        .expires
                        .saturating_add(now.saturating_sub(start.max(n.born)));
                }
            }
        }
        self.expansion = Some(Track { from, at: now });
        true
    }

    fn expires(notice: &Notice, hover: Option<u64>) -> Option<u64> {
        (hover.is_none_or(|t| notice.expires <= t)).then_some(notice.expires)
    }

    pub fn tick(&mut self, now: u64, reduced: bool) {
        self.notices.retain(|n| {
            Self::expires(n, self.hovered_at)
                .is_none_or(|at| now < at.saturating_add(if reduced { 0 } else { EXIT_VISIBLE }))
        });
        if self.notices.is_empty() {
            self.hovered_at = None;
            self.expansion = None;
        }
    }

    pub fn frames(&self, now: u64, reduced: bool) -> impl Iterator<Item = CopyFeedbackFrame> + '_ {
        let expanded = self.expansion(now, reduced);
        self.notices.iter().enumerate().filter_map(move |(i, n)| {
            let exit = Self::expires(n, self.hovered_at).filter(|at| now >= *at);
            let alpha = if let Some(at) = exit {
                let t = now.saturating_sub(at);
                if reduced || t >= EXIT_VISIBLE {
                    return None;
                }
                1.0 - ease(t)
            } else if reduced {
                1.0
            } else {
                ease(now.saturating_sub(n.born))
            };
            Some(CopyFeedbackFrame {
                id: n.id,
                format: n.format,
                alpha,
                depth: n.depth.sample(i as f32, now, reduced),
                expanded,
            })
        })
    }

    pub fn deadline(&self, now: u64, reduced: bool) -> Option<u64> {
        let expansion = self
            .expansion
            .is_some_and(|motion| motion.moving(self.expansion_target(), now, reduced));
        self.notices
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let exit = Self::expires(n, self.hovered_at);
                let leaving = exit
                    .filter(|at| now >= *at)
                    .filter(|at| now.saturating_sub(*at) < EXIT_VISIBLE);
                if !reduced
                    && (now.saturating_sub(n.born) < TRANSITION
                        || n.depth.moving(i as f32, now, reduced)
                        || expansion
                        || leaving.is_some())
                {
                    return Some(now.saturating_add(16));
                }
                exit.filter(|at| *at > now)
            })
            .min()
    }
}

impl CopyAsFormat {
    pub const fn receipt_name(self) -> &'static str {
        match self {
            Self::Html => "HTML",
            Self::Tailwind => "Tailwind",
            Self::Json => "JSON",
            Self::Png => "PNG",
            Self::Svg => "SVG",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_hold_schedules_only_the_expiry_and_exit_is_cut_at_200_ms() {
        let mut feedback = CopyFeedback::default();
        feedback.confirm(CopyAsFormat::Html, 1_000, false);
        let sample = |f: &CopyFeedback, now| f.frames(now, false).next().unwrap().alpha;
        assert_eq!(sample(&feedback, 1_000), 0.0);
        assert!((sample(&feedback, 1_100) - 0.4085).abs() < 0.002);
        assert_eq!(sample(&feedback, 1_400), 1.0);
        assert_eq!(feedback.deadline(2_000, false), Some(5_000));
        assert!((sample(&feedback, 5_100) - 0.5915).abs() < 0.002);
        feedback.tick(5_200, false);
        assert_eq!(feedback.deadline(5_200, false), None);
        assert!(feedback.frames(5_200, false).next().is_none());
    }

    #[test]
    fn confirmed_copies_stack_and_hover_pauses_expiry_without_a_busy_clock() {
        let mut feedback = CopyFeedback::default();
        feedback.confirm(CopyAsFormat::Svg, 0, false);
        feedback.confirm(CopyAsFormat::Png, 1_000, false);
        assert_eq!(feedback.frames(1_400, false).nth(1).unwrap().depth, 1.0);
        assert!(feedback.hover(true, 2_000, false));
        assert_eq!(feedback.deadline(6_000, false), None);
        assert!(feedback.frames(6_000, false).all(|f| f.expanded == 1.0));
        assert!(feedback.hover(false, 6_000, false));
        assert_eq!(feedback.deadline(6_400, false), Some(8_000));
        feedback.tick(8_000, true);
        assert_eq!(feedback.frames(8_000, true).count(), 1);
    }
}
