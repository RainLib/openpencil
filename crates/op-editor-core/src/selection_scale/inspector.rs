//! Selection-scoped, non-persistent controls for the numeric Scale tool.

use super::{ScaleAnchor, ScaleSelection};
use crate::editor_ui_state::editor_menus::Transition;
use crate::{DocRect, EditorState};

pub const SCALE_PRESETS: [f64; 9] = [0.25, 0.5, 0.75, 1.0, 2.0, 3.0, 4.0, 5.0, 10.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleField {
    Width,
    Height,
    Factor,
}

impl ScaleField {
    /// Resolve dimensions against the same layout box used for the pivot
    /// and the canvas drag. Factor accepts Pen's literal x and % suffixes.
    pub fn factor(self, draft: &str, bounds: DocRect) -> Option<f64> {
        let draft = draft.trim();
        let factor = match self {
            Self::Width => draft.parse::<f64>().ok()? / bounds.w,
            Self::Height => draft.parse::<f64>().ok()? / bounds.h,
            Self::Factor => {
                if let Some(percent) = draft.strip_suffix('%') {
                    percent.trim_end().parse::<f64>().ok()? / 100.0
                } else {
                    draft
                        .strip_suffix(['x', 'X', '×'])
                        .unwrap_or(draft)
                        .trim_end()
                        .parse::<f64>()
                        .ok()?
                }
            }
        };
        (factor.is_finite() && factor > 0.0).then_some(factor)
    }
}

/// Row-major position in the 3 × 3 grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalePivot(u8);

impl ScalePivot {
    pub const ALL: [Self; 9] = [
        Self(0),
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
        Self(8),
    ];

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    pub fn anchor(self) -> ScaleAnchor {
        ScaleAnchor {
            x: f64::from(self.0 % 3) * 0.5,
            y: f64::from(self.0 / 3) * 0.5,
        }
    }
}

impl Default for ScalePivot {
    fn default() -> Self {
        Self::ALL[4]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleButton {
    Close,
    Presets,
    Pivot(ScalePivot),
}

#[derive(Debug, Clone)]
pub struct ScaleInspector {
    source: Option<ScaleSelection>,
    pub pivot: ScalePivot,
    /// Last factor applied relative to the selection at the start of this
    /// Scale session. Opening the picker resets its label, not this base.
    pub applied_factor: f64,
    pub last_factor: f64,
    /// Relative to the captured document, only while a detached drag is held.
    pub drag_factor: Option<f64>,
    pub button_focus: Option<ScaleButton>,
    pub preset_hover: Option<usize>,
    pub preset_focus: Option<usize>,
    pub presets_open: bool,
    preset_motion: Option<Transition>,
    committed_revision: Option<u64>,
}

impl Default for ScaleInspector {
    fn default() -> Self {
        Self {
            source: None,
            pivot: ScalePivot::default(),
            applied_factor: 1.0,
            last_factor: 1.0,
            drag_factor: None,
            button_focus: None,
            preset_hover: None,
            preset_focus: None,
            presets_open: false,
            preset_motion: None,
            committed_revision: None,
        }
    }
}

impl ScaleInspector {
    pub fn source<'a>(&'a self, state: &EditorState) -> Option<&'a ScaleSelection> {
        self.source.as_ref().filter(|source| source.current(state))
    }

    pub fn retains_pivot(&self, state: &EditorState) -> bool {
        self.source.as_ref().is_some_and(|s| s.same_target(state))
    }

    pub fn replace_source(&mut self, source: Option<ScaleSelection>, retain_pivot: bool) {
        if self.source.as_ref().map(|s| s.revision) != source.as_ref().map(|s| s.revision) {
            self.drag_factor = None;
        }
        if retain_pivot && source.is_some() {
            let revision = source.as_ref().map(|s| s.revision);
            if revision != self.source.as_ref().map(|s| s.revision)
                && revision != self.committed_revision.take()
            {
                self.applied_factor = 1.0;
                self.last_factor = 1.0;
                self.presets_open = false;
                self.preset_focus = None;
                self.preset_hover = None;
                self.preset_motion = None;
            }
        } else {
            *self = Self::default();
        }
        self.source = source;
    }

    pub fn remember_commit(&mut self, factor: f64, revision: u64) {
        self.applied_factor = factor;
        self.last_factor = factor;
        self.committed_revision = Some(revision);
    }

    pub fn open_presets(&mut self, now: u64, reduced: bool) {
        let from = self.preset_alpha(now, reduced).unwrap_or(0.0);
        self.presets_open = true;
        self.preset_motion = (!reduced).then(|| Transition::between(now, from, 1.0));
        self.last_factor = 1.0;
    }

    pub fn close_presets(&mut self, now: u64, reduced: bool) -> bool {
        if !self.presets_open {
            return false;
        }
        let from = self.preset_alpha(now, reduced).unwrap_or(1.0);
        self.preset_hover = None;
        self.preset_focus = None;
        self.presets_open = false;
        self.preset_motion = (!reduced && from > 0.0).then(|| Transition::between(now, from, 0.0));
        true
    }

    pub fn preset_alpha(&self, now: u64, reduced: bool) -> Option<f32> {
        self.preset_motion
            .filter(|t| !t.done(now))
            .map(|t| t.amount(now, reduced))
            .or_else(|| self.presets_open.then_some(1.0))
    }

    pub fn preset_deadline(&self, now: u64) -> Option<u64> {
        self.preset_motion
            .filter(|t| !t.done(now))
            .map(|t| t.deadline(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_fields_normalize_literals_against_resolved_bounds() {
        let bounds = DocRect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 60.0,
        };
        for value in ["2", "2x", "2 X", "2×", "200%", " 200 % "] {
            assert_eq!(ScaleField::Factor.factor(value, bounds), Some(2.0));
        }
        for invalid in ["", "nope", "NaN", "inf", "0", "-2x", "5px", "1e900"] {
            assert_eq!(ScaleField::Factor.factor(invalid, bounds), None);
        }
        assert_eq!(ScaleField::Width.factor("150", bounds), Some(1.5));
        assert_eq!(ScaleField::Height.factor("75", bounds), Some(1.25));
        assert_eq!(ScaleField::Height.factor("75%", bounds), None);
    }

    #[test]
    fn scale_preset_display_does_not_rebase_applied_ratio() {
        let mut state = ScaleInspector::default();
        state.remember_commit(2.5, 8);
        state.open_presets(10, false);
        assert_eq!(state.last_factor, 1.0);
        assert_eq!(state.applied_factor, 2.5);
        assert_eq!(state.preset_alpha(10, false), Some(0.0));
        let midway = state.preset_alpha(85, false).unwrap();
        assert!(midway > 0.5 && midway < 1.0);
        assert_eq!(state.preset_deadline(85), Some(101));
        assert!(state.close_presets(85, false));
        assert_eq!(state.preset_alpha(85, false), Some(midway));
        assert_eq!(state.preset_alpha(235, false), None);
        assert_eq!(state.preset_deadline(235), None);
        assert_eq!(state.applied_factor, 2.5);
    }
}
