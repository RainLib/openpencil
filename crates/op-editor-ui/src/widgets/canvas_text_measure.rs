//! Editor scene measurement using the same plain-run advances and line
//! pitch as inline editing and paint, before applying any viewport scale.

use op_editor_core::canvas_line_box::CanvasLineBox;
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

pub(super) fn canvas_line_pitch(size: f32, ratio: f32, line_box: Option<CanvasLineBox>) -> f32 {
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
        CanvasTextWidth::Wrap(width) => {
            let budget = canvas_wrap_budget(width, size);
            if !budget.is_finite() || width <= 0.0 {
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
    let height = line_count as f32 * canvas_line_pitch(size, request.line_height, line_box);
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
        )
        .unwrap();
        assert_eq!(result.width, Some(130.09375));
        assert_eq!(result.height, 4.0 * 16.0 * 1.2);
    }

    #[test]
    fn uses_face_metrics_only_for_regular_upright_auto_leading() {
        let base = request("First\nSecond", CanvasTextWidth::Intrinsic);
        let face_box = CanvasLineBox {
            pitch: 19.0,
            baseline: 16.0,
        };
        let face =
            measure_canvas_text(base, |_, _, _, _, _| 40.0, |_, _, _| Some(face_box)).unwrap();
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
        )
        .is_none());
    }
}
