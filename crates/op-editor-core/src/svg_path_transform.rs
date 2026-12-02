//! Apply an SVG current transform without rasterizing the path or breaking arcs.

use glam::{DAffine2, DMat2, DVec2};

use super::{absolute_segments, localize_segments, Segment, SvgPathBounds};

pub(crate) fn transform_svg_path(d: &str, transform: DAffine2) -> Option<(String, SvgPathBounds)> {
    transform_segments(&mut absolute_segments(d)?, transform)
}

#[cfg_attr(target_arch = "wasm32", inline(never))]
pub(crate) fn transform_segments(
    segments: &mut [Segment],
    transform: DAffine2,
) -> Option<(String, SvgPathBounds)> {
    use Segment::*;
    if transform == DAffine2::IDENTITY {
        return localize_segments(segments);
    }
    let mut point = DVec2::ZERO;
    let mut start = point;
    let map = |x, y| {
        let p = transform.transform_point2(DVec2::new(x, y));
        p.is_finite().then_some((p.x, p.y))
    };
    for segment in segments.iter_mut() {
        *segment = match *segment {
            Move(x, y) => {
                start = DVec2::new(x, y);
                point = start;
                let (x, y) = map(x, y)?;
                Move(x, y)
            }
            Line(x, y) => {
                point = DVec2::new(x, y);
                let (x, y) = map(x, y)?;
                Line(x, y)
            }
            HLine(x) => {
                point.x = x;
                let (x, y) = map(point.x, point.y)?;
                Line(x, y)
            }
            VLine(y) => {
                point.y = y;
                let (x, y) = map(point.x, point.y)?;
                Line(x, y)
            }
            Cubic(x1, y1, x2, y2, x, y) => {
                point = DVec2::new(x, y);
                let (x1, y1) = map(x1, y1)?;
                let (x2, y2) = map(x2, y2)?;
                let (x, y) = map(x, y)?;
                Cubic(x1, y1, x2, y2, x, y)
            }
            SmoothCubic(x2, y2, x, y) => {
                point = DVec2::new(x, y);
                let (x2, y2) = map(x2, y2)?;
                let (x, y) = map(x, y)?;
                SmoothCubic(x2, y2, x, y)
            }
            Quad(x1, y1, x, y) => {
                point = DVec2::new(x, y);
                let (x1, y1) = map(x1, y1)?;
                let (x, y) = map(x, y)?;
                Quad(x1, y1, x, y)
            }
            SmoothQuad(x, y) => {
                point = DVec2::new(x, y);
                let (x, y) = map(x, y)?;
                SmoothQuad(x, y)
            }
            Arc(rx, ry, angle, large, sweep, x, y) => {
                point = DVec2::new(x, y);
                let (x, y) = map(x, y)?;
                if rx == 0.0 || ry == 0.0 {
                    // SVG treats either zero radius as a straight segment.
                    Line(x, y)
                } else {
                    transform_arc(transform.matrix2, rx, ry, angle, large, sweep, x, y)?
                }
            }
            Close => {
                point = start;
                Close
            }
        };
    }
    localize_segments(segments)
}

#[allow(clippy::too_many_arguments)]
fn transform_arc(
    matrix: DMat2,
    rx: f64,
    ry: f64,
    angle: f64,
    large: f64,
    sweep: f64,
    x: f64,
    y: f64,
) -> Option<Segment> {
    // The transformed ellipse is E applied to the unit circle. Its principal
    // axes are the eigenvectors of E·Eᵀ. The determinant gives the small
    // singular value without subtracting nearly equal eigenvalues.
    let e = matrix
        * DMat2::from_angle(angle.to_radians())
        * DMat2::from_diagonal(DVec2::new(rx.abs(), ry.abs()));
    let m = e * e.transpose();
    let q = m.x_axis.x - m.y_axis.y;
    let p = 2.0 * m.y_axis.x;
    let major = (0.5 * (m.x_axis.x + m.y_axis.y + q.hypot(p))).sqrt();
    let minor = e.determinant().abs() / major;
    if !major.is_finite() || !minor.is_finite() || minor <= 0.0 {
        return None;
    }
    let angle = (p.atan2(q) * 0.5).to_degrees();
    let sweep = if matrix.determinant() < 0.0 {
        1.0 - sweep
    } else {
        sweep
    };
    Some(Segment::Arc(major, minor, angle, large, sweep, x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_terms_are_mapped_as_points_and_reflection_inverts_sweep() {
        let a = DAffine2::from_scale(DVec2::new(-2.0, 3.0));
        let (d, bb) = transform_svg_path("M10 0 H20 V10 A6 4 90 0 1 25 15 Z", a).unwrap();
        assert!(d.contains('A') && d.contains(" 0 0 "), "reflected arc: {d}");
        assert!(!d.contains('H') && !d.contains('V'));
        assert!(bb.x <= -50.0 && bb.h >= 45.0);
    }
}
