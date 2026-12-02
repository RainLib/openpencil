//! Keep axis-aligned rectangles and ellipses parametric. Shapes a native
//! rectangle cannot express (such as a skewed corner or an affine ellipse)
//! become editable paths, with no bitmap or URL involved.

use glam::{DAffine2, DVec2};
use jian_ops_schema::node::container::CornerRadius;

use super::affine::{axis_aligned, length, map_rect};
use super::nodes::{path_node_from_anchors, path_node_from_geometry};
use super::*;
use crate::geometry::DocRect;
use crate::svg_path_data::{transform_segments, transform_svg_path, Segment, SvgPathBounds};

pub(super) enum Shape<'a> {
    Rect(DocRect, DVec2),
    Ellipse(DocRect),
    Points(Vec<(f64, f64)>, bool),
    Path(&'a str),
}

impl<'a> Shape<'a> {
    pub fn parse(el: &'a SvgTree, size: DVec2) -> Option<Self> {
        let horizontal = |name| el.attr(name).and_then(|v| length(v, size.x));
        let vertical = |name| el.attr(name).and_then(|v| length(v, size.y));
        let x = |name| horizontal(name).unwrap_or(0.0);
        let y = |name| vertical(name).unwrap_or(0.0);
        match el.tag.as_str() {
            "rect" => {
                let r = DocRect {
                    x: x("x"),
                    y: y("y"),
                    w: x("width"),
                    h: y("height"),
                };
                let rx = horizontal("rx");
                let ry = vertical("ry");
                let radii = DVec2::new(
                    rx.or(ry).unwrap_or_default().max(0.0).min(r.w / 2.0),
                    ry.or(rx).unwrap_or_default().max(0.0).min(r.h / 2.0),
                );
                (r.w > 0.0 && r.h > 0.0).then_some(Self::Rect(r, radii))
            }
            "ellipse" | "circle" => {
                let r = el
                    .attr("r")
                    .and_then(|v| length(v, size.length() / std::f64::consts::SQRT_2))
                    .unwrap_or(0.0);
                let (rx, ry) = if el.tag == "circle" {
                    (r, r)
                } else {
                    (x("rx"), y("ry"))
                };
                (rx > 0.0 && ry > 0.0).then_some(Self::Ellipse(DocRect {
                    x: x("cx") - rx,
                    y: y("cy") - ry,
                    w: rx * 2.0,
                    h: ry * 2.0,
                }))
            }
            "line" => Some(Self::Points(
                vec![(x("x1"), y("y1")), (x("x2"), y("y2"))],
                false,
            )),
            "polygon" | "polyline" => {
                let points = parse_point_list(el.attr("points")?);
                (points.len() >= 2).then_some(Self::Points(points, el.tag == "polygon"))
            }
            "path" => Some(Self::Path(el.attr("d")?)),
            _ => None,
        }
    }

    pub fn bounds(&self) -> Option<DocRect> {
        match self {
            Self::Rect(r, _) | Self::Ellipse(r) => Some(*r),
            Self::Points(points, _) => {
                let mut min = DVec2::splat(f64::INFINITY);
                let mut max = -min;
                for &(x, y) in points {
                    let p = DVec2::new(x, y);
                    if !p.is_finite() {
                        return None;
                    }
                    min = min.min(p);
                    max = max.max(p);
                }
                let size = max - min;
                Some(DocRect {
                    x: min.x,
                    y: min.y,
                    w: size.x,
                    h: size.y,
                })
            }
            Self::Path(d) => {
                let b = crate::svg_path_data::svg_path_bounds(d)?;
                Some(DocRect {
                    x: b.x,
                    y: b.y,
                    w: b.w,
                    h: b.h,
                })
            }
        }
    }

    pub fn node(&self, id: NodeId, name: Option<&str>, world: DAffine2) -> Option<PenNode> {
        if let Self::Points(pts, closed) = self {
            let pts: Vec<_> = pts
                .iter()
                .map(|&(x, y)| {
                    let p = world.transform_point2(DVec2::new(x, y));
                    (p.x, p.y)
                })
                .collect();
            if pts.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
                return None;
            }
            return path_node_from_anchors(id, name.unwrap_or("Path"), &pts, *closed);
        }
        if axis_aligned(world.matrix2) {
            let scale = DVec2::new(world.matrix2.x_axis.x, world.matrix2.y_axis.y).abs();
            if let Self::Rect(r, radii) = self {
                let radii = *radii * scale;
                if (radii.x - radii.y).abs() < 1e-8 || radii.min_element() == 0.0 {
                    let mut node = native("rect", id, name.unwrap_or("Rect"), map_rect(*r, world))?;
                    if let PenNode::Rectangle(rect) = &mut node {
                        if radii.min_element() > 0.0 {
                            rect.container.corner_radius = Some(CornerRadius::Uniform(radii.x));
                        }
                    }
                    return Some(node);
                }
            } else if let Self::Ellipse(r) = self {
                return native(
                    "ellipse",
                    id,
                    name.unwrap_or("Ellipse"),
                    map_rect(*r, world),
                );
            }
        }
        let fallback_name = match self {
            Self::Rect(..) => "Rect",
            Self::Ellipse(_) => "Ellipse",
            _ => "Path",
        };
        let (local, bounds) = self.baked_path(world)?;
        Some(path_node_from_geometry(
            id,
            name.unwrap_or(fallback_name),
            local,
            bounds,
        ))
    }

    fn baked_path(&self, world: DAffine2) -> Option<(String, SvgPathBounds)> {
        use Segment::*;
        // Generate shape segments directly instead of formatting coordinates
        // as SVG text just to run them through the path parser again.
        match *self {
            Self::Path(d) => transform_svg_path(d, world),
            Self::Rect(DocRect { x, y, w, h }, r) => {
                let (u, v) = (x + w, y + h);
                if r.min_element() == 0.0 {
                    return transform_segments(
                        &mut [Move(x, y), HLine(u), VLine(v), HLine(x), Close],
                        world,
                    );
                }
                let (a, b) = (r.x, r.y);
                let arc = |x, y| Arc(a, b, 0.0, 0.0, 1.0, x, y);
                transform_segments(
                    &mut [
                        Move(x + a, y),
                        HLine(u - a),
                        arc(u, y + b),
                        VLine(v - b),
                        arc(u - a, v),
                        HLine(x + a),
                        arc(x, v - b),
                        VLine(y + b),
                        arc(x + a, y),
                        Close,
                    ],
                    world,
                )
            }
            Self::Ellipse(DocRect { x, y, w, h }) => {
                let (a, b) = (w / 2.0, h / 2.0);
                let (r, c) = (x + w, y + b);
                transform_segments(
                    &mut [
                        Move(x, c),
                        Arc(a, b, 0.0, 1.0, 0.0, r, c),
                        Arc(a, b, 0.0, 1.0, 0.0, x, c),
                        Close,
                    ],
                    world,
                )
            }
            Self::Points(_, _) => None,
        }
    }
}

fn native(kind: &str, id: NodeId, name: &str, r: DocRect) -> Option<PenNode> {
    if ![r.x, r.y, r.w, r.h].into_iter().all(f64::is_finite) || r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let mut node = build_leaf_node(kind, id.as_str(), name, 0, 0, 1, 1)?;
    node.base_mut().x = Some(r.x);
    node.base_mut().y = Some(r.y);
    node.set_width_px(r.w);
    node.set_height_px(r.h);
    Some(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_primitives_keep_their_curved_shape_and_tight_box() {
        let rect = DocRect {
            x: 10.0,
            y: 20.0,
            w: 40.0,
            h: 30.0,
        };
        let world = super::super::affine::transform(Some("translate(68 0) rotate(90)"));
        let (path, box_) = Shape::Rect(rect, DVec2::new(4.0, 8.0))
            .baked_path(world)
            .unwrap();
        assert_eq!(path.matches('A').count(), 4);
        let values = [box_.x, box_.y, box_.w, box_.h];
        assert!(
            values
                .into_iter()
                .zip([18.0, 10.0, 30.0, 40.0])
                .all(|(a, b)| (a - b).abs() < 1e-9),
            "{values:?}"
        );
        let (path, box_) = Shape::Ellipse(rect).baked_path(world).unwrap();
        assert_eq!(path.matches('A').count(), 2);
        assert!((box_.w - 30.0).abs() < 1e-9 && (box_.h - 40.0).abs() < 1e-9);
    }
}
