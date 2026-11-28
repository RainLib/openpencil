//! Outline preparation for SVG `d` paths. Keep separate contours and their
//! closure, so winding-rule holes are not connected by imaginary edges.

use super::{absolute_segments, eval_cubic, segment_bounds, Segment};
use glam::DVec2;

pub struct SvgOutline {
    pub bounds: [f64; 4],
    pub contours: Vec<(Vec<DVec2>, bool)>,
}

pub fn svg_path_outline(d: &str) -> Option<SvgOutline> {
    use Segment::*;
    let segments = absolute_segments(d)?;
    let b = segment_bounds(&segments)?;
    let mut contours = Vec::new();
    let mut points = Vec::new();
    let mut current = DVec2::ZERO;
    let mut first = current;
    let mut cubic_control = None;
    let mut quad_control = None;
    for segment in segments {
        let p = DVec2::new;
        let mut next_cubic = None;
        let mut next_quad = None;
        if !matches!(segment, Move(..) | Close) && points.is_empty() {
            points.push(current);
            first = current;
        }
        current = match segment {
            Move(x, y) => {
                take(&mut points, &mut contours, false);
                first = p(x, y);
                first
            }
            Line(x, y) => p(x, y),
            HLine(x) => p(x, current.y),
            VLine(y) => p(current.x, y),
            Cubic(x1, y1, x2, y2, x, y) => {
                let end = p(x, y);
                let ctrl = p(x2, y2);
                cubic(&mut points, current, p(x1, y1), ctrl, end);
                next_cubic = Some(ctrl);
                end
            }
            SmoothCubic(x2, y2, x, y) => {
                let end = p(x, y);
                let ctrl = p(x2, y2);
                let reflected = current * 2.0 - cubic_control.unwrap_or(current);
                cubic(&mut points, current, reflected, ctrl, end);
                next_cubic = Some(ctrl);
                end
            }
            Quad(qx, qy, x, y) => {
                let ctrl = p(qx, qy);
                let end = p(x, y);
                quad(&mut points, current, ctrl, end);
                next_quad = Some(ctrl);
                end
            }
            SmoothQuad(x, y) => {
                let ctrl = current * 2.0 - quad_control.unwrap_or(current);
                let end = p(x, y);
                quad(&mut points, current, ctrl, end);
                next_quad = Some(ctrl);
                end
            }
            Arc(rx, ry, deg, large, forward, x, y) => {
                let end = p(x, y);
                if let Some(arc) =
                    super::arc::Arc::new(current, end, p(rx, ry), deg, large != 0.0, forward != 0.0)
                {
                    arc.samples(&mut points);
                }
                end
            }
            Close => {
                take(&mut points, &mut contours, true);
                cubic_control = None;
                quad_control = None;
                current = first;
                continue;
            }
        };
        if !current.is_finite() {
            return None;
        }
        points.push(current);
        cubic_control = next_cubic;
        quad_control = next_quad;
    }
    take(&mut points, &mut contours, false);
    (!contours.is_empty()).then_some(SvgOutline {
        bounds: [b.x, b.y, b.w, b.h],
        contours,
    })
}

fn take(points: &mut Vec<DVec2>, contours: &mut Vec<(Vec<DVec2>, bool)>, closed: bool) {
    if points.len() >= 2 {
        contours.push((std::mem::take(points), closed));
    } else {
        points.clear();
    }
}

fn cubic(pts: &mut Vec<DVec2>, a: DVec2, b: DVec2, c: DVec2, d: DVec2) {
    for i in 1..16 {
        let t = f64::from(i) / 16.0;
        pts.push(DVec2::new(
            eval_cubic(a.x, b.x, c.x, d.x, t),
            eval_cubic(a.y, b.y, c.y, d.y, t),
        ));
    }
}

fn quad(pts: &mut Vec<DVec2>, a: DVec2, b: DVec2, c: DVec2) {
    cubic(pts, a, a.lerp(b, 2.0 / 3.0), c.lerp(b, 2.0 / 3.0), c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_closed_contours_and_true_svg_arc_extrema() {
        let shape = svg_path_outline("M0 50 A50 50 0 0 1 100 50 Z M40 20 H60 V40 H40 Z").unwrap();
        assert!(shape
            .bounds
            .iter()
            .zip([0.0, 0.0, 100.0, 50.0])
            .all(|(a, b)| (*a - b).abs() < 1e-9));
        assert_eq!(shape.contours.len(), 2);
        assert!(shape.contours.iter().all(|(_, closed)| *closed));
        assert!(shape.contours[0].0.iter().any(|p| p.y < 1.0));
        assert_eq!(shape.contours[1].0.len(), 4);
    }
}
