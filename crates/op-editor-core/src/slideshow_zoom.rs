//! Transient camera blend for the presentation toolbar's Fit / 100% toggle.
//! No stage dimensions, preview runtime state, or document data are stored.

// Rounded directional fits from the R32 public Web sample. These are local
// approximations, not authored timings or a guessed display/input delay.
const TO_ACTUAL_MS: u64 = 380;
const TO_FIT_MS: u64 = 450;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SlideshowZoom {
    actual_size: bool,
    flight: Option<Flight>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Flight {
    from: f32,
    start_ms: u64,
}

impl SlideshowZoom {
    /// The control's target changes on activation, independently of paint.
    pub fn actual_size(self) -> bool {
        self.actual_size
    }

    fn duration_ms(self) -> u64 {
        if self.actual_size {
            TO_ACTUAL_MS
        } else {
            TO_FIT_MS
        }
    }

    fn target(self) -> f32 {
        if self.actual_size {
            1.0
        } else {
            0.0
        }
    }

    pub fn set_target(&mut self, actual_size: bool, now_ms: u64, reduced: bool) {
        if reduced {
            self.actual_size = actual_size;
            self.flight = None;
        } else if self.actual_size != actual_size {
            // Sample the current pose rather than jumping back to either
            // preset. A repeated key for the current target is a no-op.
            let from = self.amount(now_ms, false);
            self.actual_size = actual_size;
            self.flight = (from != self.target()).then_some(Flight {
                from,
                start_ms: now_ms,
            });
        }
    }

    /// Fraction between the *current* board's Fit and actual-size cameras.
    /// Resize and page changes keep this fraction, not the old screen rect.
    pub fn amount(self, now_ms: u64, reduced: bool) -> f32 {
        let target = self.target();
        let Some(flight) = self.flight.filter(|_| !reduced) else {
            return target;
        };
        let elapsed = now_ms.saturating_sub(flight.start_ms);
        if elapsed == 0 {
            return flight.from;
        }
        let duration = self.duration_ms();
        if elapsed >= duration {
            return target;
        }
        let remaining = 1.0 - elapsed as f32 / duration as f32;
        let square = remaining * remaining;
        target + (flight.from - target) * square * square
    }

    fn end_ms(self) -> Option<u64> {
        self.flight
            .map(|flight| flight.start_ms.saturating_add(self.duration_ms()))
    }

    /// Once started, even an overdue transition owes one final paint.
    /// The host retires the wake when it paints, not when the clock ticks.
    pub fn next_deadline_ms(self, now_ms: u64) -> Option<u64> {
        Some(now_ms.saturating_add(16).min(self.end_ms()?))
    }

    pub fn settle_for_paint(&mut self, now_ms: u64, reduced: bool) {
        if reduced || self.end_ms().is_some_and(|end| now_ms >= end) {
            self.finish();
        }
    }

    /// Retire the outgoing board's motion, keeping the requested preset.
    pub(crate) fn finish(&mut self) {
        self.flight = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_input_and_delivers_the_exact_endpoint_even_if_the_wake_is_late() {
        let mut zoom = SlideshowZoom::default();
        assert_eq!(zoom.next_deadline_ms(100), None);
        zoom.set_target(true, 100, false);
        assert!(zoom.actual_size());
        assert_eq!(zoom.amount(100, false), 0.0);
        assert_eq!(zoom.amount(290, false), 1.0 - 0.5_f32.powi(4));
        assert_eq!(zoom.next_deadline_ms(479), Some(480));
        assert_eq!(zoom.next_deadline_ms(630), Some(480));
        assert_eq!(zoom.amount(630, false), 1.0);
        zoom.settle_for_paint(630, false);
        assert_eq!(zoom.next_deadline_ms(630), None);
    }

    #[test]
    fn reversal_has_no_pose_jump_and_repeating_the_same_key_does_not_restart() {
        let mut zoom = SlideshowZoom::default();
        zoom.set_target(true, 100, false);
        let before = zoom.amount(184, false);
        zoom.set_target(true, 184, false);
        assert_eq!(zoom.amount(184, false), before);
        zoom.set_target(false, 184, false);
        assert!(!zoom.actual_size());
        assert_eq!(zoom.amount(184, false), before);
        assert!(zoom.amount(284, false) < before);
        assert_eq!(zoom.amount(634, false), 0.0);

        zoom.settle_for_paint(634, false);
        zoom.set_target(true, 700, false);
        zoom.set_target(false, 700, false);
        assert_eq!(zoom.next_deadline_ms(700), None);
    }

    #[test]
    fn reducing_motion_midflight_finishes_the_current_target_without_resumption() {
        let mut zoom = SlideshowZoom::default();
        zoom.set_target(true, 100, false);
        assert_eq!(zoom.amount(160, true), 1.0);
        zoom.settle_for_paint(160, true);
        assert_eq!(zoom.amount(165, false), 1.0);
        assert_eq!(zoom.next_deadline_ms(165), None);
        zoom.set_target(false, 180, true);
        assert_eq!(zoom.amount(181, false), 0.0);
        assert_eq!(zoom.next_deadline_ms(181), None);
    }
}
