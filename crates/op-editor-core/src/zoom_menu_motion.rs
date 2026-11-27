//! The zoom popover's motion is independent of the Command Palette.

use jian_core::{action::services::Easing, motion::ease};

const DURATION: u64 = 150;

#[derive(Debug, Clone, Copy)]
pub struct ZoomMenuSample {
    pub opacity: f32,
    pub scale: f32,
    pub y_shift: f32,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ZoomMenuMotion {
    phase: Phase,
}

#[derive(Debug, Default, Clone, Copy)]
enum Phase {
    #[default]
    Closed,
    Opening(Option<u64>),
    Closing {
        started: Option<u64>,
        from: ZoomMenuSample,
    },
}

impl ZoomMenuMotion {
    pub(super) fn open(&mut self) {
        self.phase = Phase::Opening(None);
    }

    pub(super) fn close(&mut self, now: u64, reduced: bool) {
        self.phase = self
            .sample(now, reduced)
            .filter(|s| s.opacity > 0.0 && !reduced)
            .map_or(Phase::Closed, |from| Phase::Closing {
                started: None,
                from,
            });
    }

    pub fn begin_frame(&mut self, now: u64, reduced: bool) {
        match &mut self.phase {
            Phase::Opening(start) => {
                start.get_or_insert(now);
            }
            Phase::Closing { started, .. } => {
                if reduced || now.saturating_sub(*started.get_or_insert(now)) >= DURATION {
                    self.phase = Phase::Closed;
                }
            }
            Phase::Closed => {}
        }
    }

    pub fn sample(&self, now: u64, reduced: bool) -> Option<ZoomMenuSample> {
        let elapsed = |start: Option<u64>| now.saturating_sub(start.unwrap_or(now));
        match self.phase {
            Phase::Closed => None,
            Phase::Opening(start) => {
                let alpha = if reduced {
                    1.0
                } else {
                    progress(elapsed(start))
                };
                Some(ZoomMenuSample {
                    opacity: alpha,
                    scale: 0.95 + 0.05 * alpha,
                    y_shift: 8.0 * (1.0 - alpha),
                })
            }
            Phase::Closing { started, from } => {
                let t = elapsed(started);
                let remain = 1.0 - progress(t);
                (!reduced && t < DURATION).then_some(ZoomMenuSample {
                    opacity: from.opacity * remain,
                    scale: 0.95 + (from.scale - 0.95) * remain,
                    // A settled menu has zero exit translation. An
                    // interrupted entrance only finishes the outstanding rise.
                    y_shift: from.y_shift * remain,
                })
            }
        }
    }

    pub fn deadline(&self, now: u64, reduced: bool) -> Option<u64> {
        let start = match self.phase {
            Phase::Closed => return None,
            Phase::Opening(start) | Phase::Closing { started: start, .. } => start,
        };
        let end = start.unwrap_or(now).saturating_add(DURATION);
        (!reduced && now < end).then(|| now.saturating_add(16).min(end))
    }
}

fn progress(elapsed: u64) -> f32 {
    let t = elapsed.min(DURATION) as f32 / DURATION as f32;
    if t == 0.0 || t == 1.0 {
        t
    } else {
        ease(Easing::CubicBezier(0.25, 0.1, 0.25, 1.0), t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asymmetric_zoom_motion_is_150_ms_css_ease() {
        let mut motion = ZoomMenuMotion::default();
        motion.open();
        motion.begin_frame(10, false);
        let start = motion.sample(10, false).unwrap();
        assert_eq!((start.opacity, start.scale, start.y_shift), (0., 0.95, 8.));
        let middle = motion.sample(85, false).unwrap();
        // The CSS 'ease' segment is not the animation's linear outer timing.
        assert!((middle.opacity - 0.8024).abs() < 0.002);
        assert!((middle.y_shift - 8.0 * (1.0 - middle.opacity)).abs() < 0.001);
        assert_eq!(motion.deadline(159, false), Some(160));
        assert_eq!(motion.deadline(160, false), None);
        motion.close(160, false);
        motion.begin_frame(161, false);
        let middle = motion.sample(236, false).unwrap();
        assert!((middle.opacity - 0.1976).abs() < 0.002);
        assert_eq!(middle.y_shift, 0.0);
        assert!(motion.sample(310, false).is_some());
        assert!(motion.sample(311, false).is_none());
    }

    #[test]
    fn reduced_motion_has_no_intermediate_pose_or_exit() {
        let mut motion = ZoomMenuMotion::default();
        motion.open();
        let settled = motion.sample(0, true).unwrap();
        assert_eq!(
            (settled.opacity, settled.scale, settled.y_shift),
            (1., 1., 0.)
        );
        assert!(motion.deadline(0, true).is_none());
        motion.close(0, true);
        assert!(motion.sample(0, true).is_none());
    }
}
