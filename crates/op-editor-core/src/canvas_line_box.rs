//! Optional face-derived line metrics for the professional canvas only.

use std::collections::BTreeMap;

pub type CanvasLineBoxes = BTreeMap<String, CanvasLineBox>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasLineBox {
    pub pitch: f32,
    pub baseline: f32,
}

impl CanvasLineBox {
    /// Convert a resolved face's doc-pixel metrics into an Auto line box.
    /// Round the single line, not the final paragraph after multiplication.
    pub fn from_face_metrics(ascent: f32, natural_height: f32) -> Option<Self> {
        let pitch = natural_height.round();
        let baseline = ascent.round();
        (pitch.is_finite() && baseline.is_finite() && baseline > 0.0 && pitch >= baseline)
            .then_some(Self { pitch, baseline })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_metrics_round_each_line_and_do_not_invent_missing_metrics() {
        assert_eq!(
            CanvasLineBox::from_face_metrics(11.625, 14.51953125),
            Some(CanvasLineBox {
                pitch: 15.0,
                baseline: 12.0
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
}
