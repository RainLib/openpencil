//! Optional face-derived line metrics for the professional canvas only.

use std::{collections::BTreeMap, ops::Range, sync::Arc};

pub type CanvasLineBoxes = BTreeMap<String, CanvasLineBox>;

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasLineBox {
    pub pitch: f32,
    pub baseline: f32,
    emergency_wrap: Option<Arc<CanvasEmergencyWrap>>,
}

/// Backend-shaped line bytes for a committed, regular run. The width and
/// source string also guard against applying stale ranges to an edit draft.
#[derive(Debug, PartialEq)]
pub struct CanvasEmergencyWrap {
    text: String,
    width: f32,
    ranges: Vec<Range<usize>>,
}

impl CanvasEmergencyWrap {
    pub fn from_ranges(text: &str, width: f32, ranges: Vec<Range<usize>>) -> Option<Self> {
        if !is_emergency_wrap_candidate(text) || !width.is_finite() || width <= 0.0 {
            return None;
        }
        let bytes = text.as_bytes();
        let mut start = 0;
        let mut emergency = false;
        for range in &ranges {
            // The scoped ASCII path uses the same indices in both hosts.
            // Never drop spaces, repeat a byte, or invent an empty range.
            if range.start != start || range.end <= start || range.end > bytes.len() {
                return None;
            }
            start = range.end;
            emergency |= start < bytes.len()
                && bytes[start - 1].is_ascii_alphanumeric()
                && bytes[start].is_ascii_alphanumeric();
        }
        // Ordinary breaks still use the existing editor wrapping tolerance.
        (start == bytes.len() && emergency).then(|| Self {
            text: text.to_owned(),
            width,
            ranges,
        })
    }

    pub fn line_count(&self) -> usize {
        self.ranges.len()
    }
}

impl CanvasLineBox {
    /// Convert a resolved face's doc-pixel metrics into an Auto line box.
    /// Round the single line, not the final paragraph after multiplication.
    pub fn from_face_metrics(ascent: f32, natural_height: f32) -> Option<Self> {
        let pitch = natural_height.round();
        let baseline = ascent.round();
        (pitch.is_finite() && baseline.is_finite() && baseline > 0.0 && pitch >= baseline)
            .then_some(Self {
                pitch,
                baseline,
                emergency_wrap: None,
            })
    }

    pub fn with_emergency_wrap(mut self, plan: CanvasEmergencyWrap) -> Self {
        self.emergency_wrap = Some(Arc::new(plan));
        self
    }

    /// Scene width associated with the prepared fixed-width lines.
    pub fn emergency_width(&self) -> Option<f32> {
        self.emergency_wrap.as_deref().map(|plan| plan.width)
    }

    pub fn emergency_ranges(&self, text: &str, width: f32) -> Option<&[Range<usize>]> {
        self.emergency_wrap
            .as_deref()
            .filter(|plan| plan.width == width && plan.text == text)
            .map(|plan| plan.ranges.as_slice())
    }
}

/// Only the single face tested against the public reference opts in. A label
/// selects the candidate scope; hosts must still resolve real paint metrics.
pub fn canvas_line_box_candidate(family: &str) -> bool {
    family.trim().eq_ignore_ascii_case("Inter")
}

pub fn is_plain_latin_canvas_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_graphic() || b == b' ' || b == b'\n')
}

/// R112's observed common cross-host scope. No hard paragraphs, controls,
/// tracking or shaping across mixed scripts are implied by this predicate.
pub fn is_emergency_wrap_candidate(text: &str) -> bool {
    text.bytes().any(|b| b.is_ascii_alphanumeric())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_metrics_round_each_line_and_do_not_invent_missing_metrics() {
        assert_eq!(
            CanvasLineBox::from_face_metrics(11.625, 14.51953125),
            Some(CanvasLineBox {
                pitch: 15.0,
                baseline: 12.0,
                emergency_wrap: None,
            })
        );
        assert_eq!(
            CanvasLineBox::from_face_metrics(15.5, 19.359375)
                .unwrap()
                .baseline,
            16.0
        );
        assert!(CanvasLineBox::from_face_metrics(f32::NAN, 15.0).is_none());
        assert!(CanvasLineBox::from_face_metrics(16.0, 12.0).is_none());
        assert!(!is_plain_latin_canvas_text("Studio 笔记"));
        assert!(!canvas_line_box_candidate("Inter, sans-serif"));
    }

    #[test]
    fn emergency_ranges_are_complete_and_cannot_leak_across_scene_changes() {
        let text = "Text for alignment";
        let ranges = vec![0..9, 9..16, 16..18];
        let wrap = CanvasEmergencyWrap::from_ranges(text, 68.0, ranges.clone()).unwrap();
        let line_box = CanvasLineBox::from_face_metrics(15.5, 19.359375)
            .unwrap()
            .with_emergency_wrap(wrap);
        assert_eq!(
            line_box.emergency_ranges(text, 68.0),
            Some(ranges.as_slice())
        );
        assert!(line_box.emergency_ranges(text, 69.0).is_none());
        assert!(line_box
            .emergency_ranges("Text for Alignment", 68.0)
            .is_none());
        assert!(CanvasEmergencyWrap::from_ranges(text, 68.0, vec![0..8, 9..16, 16..18]).is_none());
        assert!(
            CanvasEmergencyWrap::from_ranges("Studio notes", 72.0, vec![0..7, 7..12]).is_none()
        );
        assert!(
            CanvasEmergencyWrap::from_ranges("re-alignment", 88.0, vec![0..3, 3..12]).is_none()
        );
    }
}
