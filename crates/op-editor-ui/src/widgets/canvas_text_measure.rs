//! Editor scene measurement using the same plain-run advances and line
//! pitch as inline editing and paint, before applying any viewport scale.

use std::ops::Range;

use op_editor_core::canvas_line_box::{CanvasEmergencyWrap, CanvasLineBox};
use op_pen_loader::{CanvasTextMeasureRequest, CanvasTextMeasurement, CanvasTextWidth};

pub(super) fn canvas_font_size(size: f32) -> f32 {
    if size > 0.0 {
        size
    } else {
        13.0
    }
}

pub(super) fn canvas_font_weight(weight: u16) -> u16 {
    if weight > 0 {
        weight
    } else {
        400
    }
}

pub(super) fn canvas_line_pitch(size: f32, ratio: f32, line_box: Option<&CanvasLineBox>) -> f32 {
    line_box.map_or_else(|| size * if ratio > 0.0 { ratio } else { 1.2 }, |m| m.pitch)
}

pub(super) fn canvas_wrap_budget(width: f32, size: f32) -> f32 {
    // The canvas allows a small spill past the width at a line boundary.
    width + (width * 0.05).ceil().min((size * 0.5).ceil())
}

pub(super) fn canvas_paint_family(family: &str) -> &str {
    if family.trim().is_empty() {
        "system-ui"
    } else {
        family
    }
}

/// Measure eligible freeform text with the host's own canvas metrics. A hard
/// break creates a line box even if that line has no ink. Auto width has no
/// wrap budget, so its widest painted line, not a concatenated or wrapped
/// paragraph, supplies the advance. `None` leaves the legacy path in charge.
pub fn measure_canvas_text(
    request: CanvasTextMeasureRequest<'_>,
    mut advance: impl FnMut(&str, &str, f32, u16, bool) -> f32,
    line_metrics: impl FnOnce(&str, &str, f32) -> Option<CanvasLineBox>,
    emergency_ranges: impl FnOnce(&str, &str, f32, f32) -> Option<Vec<Range<usize>>>,
) -> Option<CanvasTextMeasurement> {
    let size = canvas_font_size(request.size);
    let weight = canvas_font_weight(request.weight);
    let family = canvas_paint_family(request.family);
    if !size.is_finite() {
        return None;
    }
    // Reuse the existing regular/upright Auto-leading face metrics when
    // available. Other styles keep the current painter's leading rule.
    let line_box = if request.line_height == 0.0 && weight == 400 && !request.italic {
        line_metrics(request.text, family, size)
    } else {
        None
    };
    let mut measure_line = |line: &str| {
        if line.is_empty() {
            return Some(0.0);
        }
        let w = advance(line, family, size, weight, request.italic);
        (w.is_finite() && (w > 0.0 || (w == 0.0 && line.trim().is_empty()))).then_some(w)
    };
    let (width, line_count) = match request.width {
        CanvasTextWidth::Intrinsic => {
            let mut widest = 0.0_f32;
            let mut count = 0;
            for line in request.text.split('\n') {
                widest = widest.max(measure_line(line)?);
                count += 1;
            }
            (Some(widest), count)
        }
        CanvasTextWidth::Wrap(authored_width) => {
            let width = authored_width as f32;
            let budget = canvas_wrap_budget(width, size);
            if !budget.is_finite() || width <= 0.0 {
                return None;
            }
            // Pen's visible lines and edit box snap the break budget up to
            // the next doc pixel, even when the Inspector still shows the
            // exact fractional width. Never snap the scene or authored W.
            // Store the same byte slices for measurement, paint and caret.
            if request.emergency_wrap && line_box.is_some() {
                if let Some(plan) =
                    emergency_ranges(request.text, family, size, authored_width.ceil() as f32)
                        .and_then(|ranges| {
                            CanvasEmergencyWrap::from_ranges(request.text, width, ranges)
                        })
                {
                    let height = plan.line_count() as f32
                        * canvas_line_pitch(size, request.line_height, line_box.as_ref());
                    return height.is_finite().then(|| CanvasTextMeasurement {
                        width: None,
                        height,
                        line_box: line_box.map(|m| m.with_emergency_wrap(plan)),
                    });
                }
            }
            if authored_width.fract() != 0.0 {
                // No emergency. Preserve the existing fractional layout
                // instead of introducing a separate Auto-leading change.
                return None;
            }
            let mut usable = true;
            let lines = super::super::canvas_text_wrap::wrap_lines_with_width(
                request.text,
                budget,
                |line| {
                    measure_line(line).unwrap_or_else(|| {
                        usable = false;
                        0.0
                    })
                },
            );
            if !usable {
                return None;
            }
            (None, lines.len())
        }
    };
    let height =
        line_count as f32 * canvas_line_pitch(size, request.line_height, line_box.as_ref());
    (height.is_finite()).then_some(CanvasTextMeasurement {
        width,
        height,
        line_box,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str, width: CanvasTextWidth) -> CanvasTextMeasureRequest<'_> {
        CanvasTextMeasureRequest {
            text,
            family: "",
            size: 16.0,
            weight: 0,
            italic: false,
            line_height: 0.0,
            width,
            emergency_wrap: false,
        }
    }

    #[test]
    fn intrinsic_advance_uses_the_widest_hard_line_and_keeps_blank_lines() {
        let result = measure_canvas_text(
            request("short\n\nText for alignment\n", CanvasTextWidth::Intrinsic),
            |run, family, size, weight, italic| {
                assert_eq!(
                    (family, size, weight, italic),
                    ("system-ui", 16.0, 400, false)
                );
                match run {
                    "short" => 41.25,
                    "Text for alignment" => 130.09375,
                    _ => panic!("unexpected measured run"),
                }
            },
            |_, _, _| None,
            |_, _, _, _| panic!("intrinsic width is not constrained"),
        )
        .unwrap();
        assert_eq!(result.width, Some(130.09375));
        assert_eq!(result.height, 4.0 * 16.0 * 1.2);
    }

    #[test]
    fn uses_face_metrics_only_for_regular_upright_auto_leading() {
        let base = request("First\nSecond", CanvasTextWidth::Intrinsic);
        let face_box = CanvasLineBox::from_face_metrics(16.0, 19.0).unwrap();
        let face = measure_canvas_text(
            base,
            |_, _, _, _, _| 40.0,
            |_, _, _| Some(face_box.clone()),
            |_, _, _, _| None,
        )
        .unwrap();
        assert_eq!(face.line_box, Some(face_box));
        assert_eq!(face.height, 38.0);

        let styled = CanvasTextMeasureRequest {
            weight: 700,
            italic: true,
            line_height: 1.5,
            size: 0.0,
            ..base
        };
        let styled = measure_canvas_text(
            styled,
            |_, _, size, weight, italic| {
                assert_eq!((size, weight, italic), (13.0, 700, true));
                55.25
            },
            |_, _, _| panic!("explicit leading does not use the face override"),
            |_, _, _, _| None,
        )
        .unwrap();
        assert_eq!(styled.width, Some(55.25));
        assert_eq!(styled.height, 39.0);
        assert!(styled.line_box.is_none());
    }

    #[test]
    fn fixed_width_keeps_the_paint_wrap_budget_and_no_width_override() {
        let dimensions = |width| {
            measure_canvas_text(
                request("Studio notes", CanvasTextWidth::Wrap(width)),
                |run, _, _, _, _| run.len() as f32 * 7.5,
                |_, _, _| None,
                |_, _, _, _| None,
            )
            .unwrap()
        };
        assert_eq!(dimensions(72.0).width, None);
        assert_eq!(dimensions(72.0).height, 2.0 * 16.0 * 1.2);
        assert_eq!(dimensions(87.0).height, 16.0 * 1.2);
        assert!(measure_canvas_text(
            request("Studio notes", CanvasTextWidth::Wrap(72.0)),
            |_, _, _, _, _| 0.0,
            |_, _, _| None,
            |_, _, _, _| None,
        )
        .is_none());
    }

    #[test]
    fn measures_the_exact_prepared_emergency_ranges_without_authoring_width() {
        let text = "Text for alignment";
        let result = measure_canvas_text(
            CanvasTextMeasureRequest {
                family: "Inter",
                emergency_wrap: true,
                ..request(text, CanvasTextWidth::Wrap(68.0))
            },
            |_, _, _, _, _| panic!("the paint width cannot decide this split"),
            |_, _, _| CanvasLineBox::from_face_metrics(16.0, 19.0),
            |t, family, size, width| {
                assert_eq!((t, family, size, width), (text, "Inter", 16.0, 68.0));
                Some(vec![0..9, 9..16, 16..18])
            },
        )
        .unwrap();
        assert_eq!((result.width, result.height), (None, 57.0));
        assert_eq!(
            result.line_box.unwrap().emergency_ranges(text, 68.0),
            Some(&[0..9, 9..16, 16..18][..])
        );
    }

    #[test]
    fn ordinary_breaks_keep_the_legacy_spill_budget() {
        let text = "Studio notes";
        let result = measure_canvas_text(
            CanvasTextMeasureRequest {
                family: "Inter",
                emergency_wrap: true,
                ..request(text, CanvasTextWidth::Wrap(92.0))
            },
            |run, _, _, _, _| if run == text { 94.0 } else { 40.0 },
            |_, _, _| CanvasLineBox::from_face_metrics(16.0, 19.0),
            |_, _, _, _| Some(vec![0..7, 7..12]),
        )
        .unwrap();
        assert_eq!(result.height, 19.0);
        assert!(result
            .line_box
            .unwrap()
            .emergency_ranges(text, 92.0)
            .is_none());
    }

    #[test]
    fn snaps_authored_width_before_narrowing_and_leaves_fractional_ordinary_wrap_untouched() {
        let text = "alignment";
        let width = 68.000_001_f64;
        let scene_width = width as f32;
        assert_eq!(scene_width, 68.0);
        let spec = CanvasTextMeasureRequest {
            family: "Inter",
            emergency_wrap: true,
            ..request(text, CanvasTextWidth::Wrap(width))
        };
        let face = |_: &str, _: &str, _: f32| CanvasLineBox::from_face_metrics(16.0, 19.0);
        let result = measure_canvas_text(
            spec,
            |_, _, _, _, _| 73.0,
            face,
            |_, _, _, budget| {
                assert_eq!(budget, 69.0);
                Some(vec![0..8, 8..9])
            },
        )
        .unwrap();
        assert_eq!((result.width, result.height), (None, 38.0));
        let metrics = result.line_box.unwrap();
        assert_eq!(
            metrics.emergency_ranges(text, scene_width),
            Some(&[0..8, 8..9][..])
        );
        assert!(metrics
            .emergency_ranges(text, width.ceil() as f32)
            .is_none());
        assert!(measure_canvas_text(
            spec,
            |_, _, _, _, _| 73.0,
            face,
            |_, _, _, _| Some(vec![0..9])
        )
        .is_none());
    }
}
