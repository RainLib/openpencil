//! Authored path stroke geometry shared by the scene and native/browser backends.

use std::borrow::Cow;

use crate::geometry::{Color, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStrokeCap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStrokeJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PathDashPlacement {
    #[default]
    Continuous,
    BoxSideFit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StrokePattern {
    intervals: Vec<f32>,
    phase: f32,
    placement: PathDashPlacement,
    pub cap: PathStrokeCap,
    pub join: PathStrokeJoin,
}

impl StrokePattern {
    pub fn solid(cap: PathStrokeCap, join: PathStrokeJoin) -> Self {
        Self {
            intervals: Vec::new(),
            phase: 0.0,
            placement: PathDashPlacement::Continuous,
            cap,
            join,
        }
    }

    pub fn new(
        values: &[f32],
        phase: f32,
        cap: PathStrokeCap,
        join: PathStrokeJoin,
    ) -> Option<Self> {
        if values.is_empty() || !values.iter().all(|v| v.is_finite() && *v >= 0.0) {
            return None;
        }
        let mut intervals = values.to_vec();
        if intervals.len() % 2 == 1 {
            intervals.extend_from_slice(values);
        }
        let length: f32 = intervals.iter().sum();
        if !length.is_finite() || length <= 0.0 {
            return None;
        }
        let phase = if phase.is_finite() {
            phase.rem_euclid(length)
        } else {
            0.0
        };
        Some(Self {
            intervals,
            phase,
            placement: PathDashPlacement::Continuous,
            cap,
            join,
        })
    }

    pub fn intervals(&self) -> &[f32] {
        &self.intervals
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn with_placement(mut self, placement: PathDashPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn placement(&self) -> PathDashPlacement {
        self.placement
    }

    pub fn scaled_intervals(&self, scale: f32) -> Cow<'_, [f32]> {
        if scale == 1.0 {
            Cow::Borrowed(self.intervals())
        } else {
            Cow::Owned(self.intervals.iter().map(|length| length * scale).collect())
        }
    }
}

/// A fitted centreline. The width is already in painter units; the
/// scale converts the document's dash spacing and phase to those units.
pub struct PatternedPath<'a> {
    pub d: &'a str,
    pub rect: Rect,
    pub color: Color,
    pub width: f32,
    pub scale: f32,
    pub pattern: &'a StrokePattern,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_odd_cycles_up_and_normalizes_negative_phase() {
        let make = |values: &[f32], phase| {
            StrokePattern::new(values, phase, PathStrokeCap::Round, PathStrokeJoin::Miter)
        };
        assert!(make(&[0.0, 0.0], 0.0).is_none());
        assert!(make(&[1.0, f32::INFINITY], 0.0).is_none());
        assert!(make(&[1.0, -1.0], 0.0).is_none());
        let pattern = make(&[0.0, 2.0, 3.0], -1.0).unwrap();
        assert_eq!(pattern.intervals(), &[0.0, 2.0, 3.0, 0.0, 2.0, 3.0]);
        assert_eq!(pattern.phase(), 9.0);
        assert_eq!(pattern.placement(), PathDashPlacement::Continuous);
        let fitted = pattern
            .clone()
            .with_placement(PathDashPlacement::BoxSideFit);
        assert_eq!(fitted.placement(), PathDashPlacement::BoxSideFit);
        assert_eq!(fitted.intervals(), pattern.intervals());
        assert_eq!(fitted.phase(), pattern.phase());
        assert_eq!(
            &*pattern.scaled_intervals(2.0),
            &[0.0, 4.0, 6.0, 0.0, 4.0, 6.0]
        );
    }
}
