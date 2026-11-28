//! Hit the same filled subpaths the SVG painter draws, rather than the
//! whole bounding box or a polyline connecting unrelated contours.

use super::{distance_point_to_segment, Point2D, SceneNode};

#[derive(Debug, Clone, PartialEq)]
pub struct SvgHitContour {
    pub points: Vec<Point2D>,
    pub closed: bool,
}

pub(super) fn contains(
    node: &SceneNode,
    contours: &[SvgHitContour],
    p: Point2D,
    zoom: f32,
) -> bool {
    let b = node.bounds;
    let stroke_slack = node.stroke.map(|s| s.width * 0.5 + 4.0 / zoom.max(0.0001));
    let slack = stroke_slack.unwrap_or(0.0);
    let q = p - b.origin;
    if q.x < -slack || q.y < -slack || q.x > b.size.x + slack || q.y > b.size.y + slack {
        return false;
    }
    let fill = node.fill.is_some()
        || node.gradient.is_some()
        || node.shader.is_some()
        || !node.fill_layers.is_empty();
    let mut winding = 0i32;
    for contour in contours {
        let points = &contour.points;
        if points.len() < 2 {
            continue;
        }
        for i in 0..points.len() {
            let closing = i + 1 == points.len();
            let a = points[i] * b.size;
            let c = points[if closing { 0 } else { i + 1 }] * b.size;
            if let Some(slack) = stroke_slack {
                if (!closing || contour.closed) && distance_point_to_segment(q, a, c) <= slack {
                    return true;
                }
            }
            // Fill implicitly closes even an open subpath. Count signed
            // crossings so nonzero and evenodd remain distinct.
            if fill
                && (a.y > q.y) != (c.y > q.y)
                && q.x < a.x + (c.x - a.x) * (q.y - a.y) / (c.y - a.y)
            {
                winding += if c.y > a.y { 1 } else { -1 };
            }
        }
    }
    if node.even_odd_fill {
        winding & 1 != 0
    } else {
        winding != 0
    }
}
