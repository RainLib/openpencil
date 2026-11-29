//! Local SVG paint servers as placed, editable gradient fills.

use glam::{DAffine2, DVec2};
use jian_ops_schema::style::{
    GradientStop, LinearBoxGeometry, LinearGradientBody, RadialBoxGeometry, RadialGradientBody,
};
use op_util::hex_color::{parse_hex_rgba8, HexOptions};
use std::collections::HashMap;

use super::affine::{length, transform};
use super::{
    extract_style_or_attr, opacity, parse_svg_color, solid_fill, PenFill, SvgLinearPlacement,
    SvgTree,
};
use crate::geometry::DocRect;

pub(super) struct Gradients<'a> {
    by_id: HashMap<&'a str, &'a SvgTree>,
    placement: SvgLinearPlacement,
}

impl<'a> Gradients<'a> {
    pub fn from_tree(tree: &'a [SvgTree], placement: SvgLinearPlacement) -> Self {
        let mut out = Self {
            by_id: HashMap::new(),
            placement,
        };
        out.collect(tree);
        out
    }

    fn collect(&mut self, tree: &'a [SvgTree]) {
        for el in tree {
            if matches!(el.tag.as_str(), "lineargradient" | "radialgradient") {
                if let Some(id) = el.attr("id") {
                    self.by_id.entry(id).or_insert(el);
                }
            } else {
                self.collect(&el.children);
            }
        }
    }

    pub fn fill(
        &self,
        raw: &str,
        bounds: DocRect,
        painted: DocRect,
        world: DAffine2,
        user_size: DVec2,
        opacity: Option<f32>,
    ) -> Option<PenFill> {
        let mut el = *self.by_id.get(local_reference(raw)?.0)?;
        let radial = el.tag == "radialgradient";
        let mut chain = vec![el];
        while let Some(next) = el
            .attr("href")
            .or_else(|| el.attr("xlink:href"))
            .and_then(|href| href.strip_prefix('#'))
            .and_then(|id| self.by_id.get(id))
            .copied()
        {
            if chain.len() >= 16 || chain.iter().any(|other| std::ptr::eq(*other, next)) {
                return None;
            }
            chain.push(next);
            el = next;
        }
        let attr = |key| chain.iter().find_map(|node| node.attr(key));
        if attr("spreadmethod").is_some_and(|v| v != "pad") {
            return None;
        }
        let children = &chain
            .iter()
            .find(|node| node.children.iter().any(|el| el.tag == "stop"))?
            .children;
        let stops = read_stops(children);
        let last = *stops.last()?;
        let solid = || {
            let mut fill = solid_fill(&hex(last.1));
            if let PenFill::Solid(value) = &mut fill {
                value.opacity = opacity;
            }
            fill
        };
        if stops.len() == 1 {
            return Some(solid());
        }

        let user_space = attr("gradientunits") == Some("userSpaceOnUse");
        let size = if user_space { user_size } else { DVec2::ONE };
        let coordinate = |key, fallback, base| length(attr(key).unwrap_or(fallback), base);
        let space = if user_space {
            DAffine2::IDENTITY
        } else {
            DAffine2::from_scale_angle_translation(
                DVec2::new(bounds.w, bounds.h),
                0.0,
                DVec2::new(bounds.x, bounds.y),
            )
        };
        let map = world * space * transform(attr("gradienttransform"));
        if radial {
            let radius_base = size.x.hypot(size.y) / std::f64::consts::SQRT_2;
            let radius = coordinate("r", "50%", radius_base)?;
            if radius < 0.0 {
                return None;
            }
            if radius == 0.0 {
                return Some(solid());
            }
            let center = DVec2::new(
                coordinate("cx", "50%", size.x)?,
                coordinate("cy", "50%", size.y)?,
            );
            // Pen's editable import collapses focal circles to the outer
            // circle's centre. Keep the authored ellipse transform exact.
            let box_geometry = placed_radial(map, center, radius, painted)?;
            return Some(PenFill::RadialGradient(RadialGradientBody {
                cx: None,
                cy: None,
                radius: None,
                box_geometry: Some(box_geometry),
                stops: gradient_stops(stops),
                explain: None,
                opacity,
                blend_mode: None,
            }));
        }
        let a = DVec2::new(
            coordinate("x1", "0%", size.x)?,
            coordinate("y1", "0%", size.y)?,
        );
        let b = DVec2::new(
            coordinate("x2", "100%", size.x)?,
            coordinate("y2", "0%", size.y)?,
        );
        let v = b - a;
        if v.length_squared() == 0.0 {
            return Some(solid());
        }
        let (angle, box_geometry) = placed_geometry(map, a, v, painted, self.placement)?;
        Some(PenFill::LinearGradient(LinearGradientBody {
            angle: Some(angle),
            box_geometry: Some(box_geometry),
            stops: gradient_stops(stops),
            explain: None,
            opacity,
            blend_mode: None,
        }))
    }
}

fn placed_radial(
    map: DAffine2,
    center: DVec2,
    radius: f64,
    painted: DocRect,
) -> Option<RadialBoxGeometry> {
    let dims = DVec2::new(painted.w, painted.h);
    if !dims.is_finite() || dims.min_element() <= 0.0 {
        return None;
    }
    let center = (map.transform_point2(center) - DVec2::new(painted.x, painted.y)) / dims;
    let x = (map.matrix2.x_axis * radius) / dims;
    let y = (map.matrix2.y_axis * radius) / dims;
    let determinant = x.perp_dot(y);
    (center.is_finite()
        && x.is_finite()
        && y.is_finite()
        && determinant.is_finite()
        && determinant != 0.0)
        .then_some(RadialBoxGeometry {
            center: center.to_array(),
            axes: [x.to_array(), y.to_array()],
        })
}

fn placed_geometry(
    map: DAffine2,
    start: DVec2,
    vector: DVec2,
    painted: DocRect,
    placement: SvgLinearPlacement,
) -> Option<(f64, LinearBoxGeometry)> {
    let dims = DVec2::new(painted.w, painted.h);
    let determinant = map.matrix2.determinant();
    if !map.is_finite()
        || !determinant.is_finite()
        || determinant == 0.0
        || !dims.is_finite()
        || dims.min_element() <= 0.0
    {
        return None;
    }
    let (box_axis, length) = match placement {
        SvgLinearPlacement::SvgAppearance => {
            // Under an affine transform the SVG scalar field follows the
            // inverse-transpose normal, not the line through the endpoints.
            let gradient_space = vector / vector.length_squared();
            let axis = (map.matrix2.inverse().transpose() * gradient_space) * dims;
            (axis, axis.x.hypot(axis.y).recip())
        }
        SvgLinearPlacement::PenEndpoints => {
            // The mapped endpoint delta in the final Path box. Transforming
            // the vector directly avoids subtracting the world translation.
            let axis = (map.matrix2 * vector) / dims;
            (axis, axis.x.hypot(axis.y))
        }
    };
    let center =
        (map.transform_point2(start + vector * 0.5) - DVec2::new(painted.x, painted.y)) / dims;
    if !length.is_finite() || length <= 0.0 || !center.is_finite() {
        return None;
    }
    let angle = box_axis.x.atan2(-box_axis.y).to_degrees().rem_euclid(360.0);
    Some((
        if angle == 360.0 { 0.0 } else { angle },
        LinearBoxGeometry {
            center: center.to_array(),
            length,
        },
    ))
}

/// Only a fragment is a local paint server. Never resolve a file or URL.
pub(super) fn local_reference(raw: &str) -> Option<(&str, &str)> {
    let body = raw.trim().strip_prefix("url(")?;
    let (fragment, fallback) = body.split_once(')')?;
    let fragment = fragment.trim().trim_matches(['\"', '\'']);
    Some((fragment.strip_prefix('#')?, fallback.trim()))
}

type Stops = Vec<(f64, [u8; 4])>;

fn gradient_stops(stops: Stops) -> Vec<GradientStop> {
    stops
        .into_iter()
        .map(|(offset, color)| GradientStop {
            offset: offset as f32,
            color: hex(color),
        })
        .collect()
}

fn read_stops(children: &[SvgTree]) -> Stops {
    let mut previous: f64 = 0.0;
    children
        .iter()
        .filter(|el| el.tag == "stop")
        .filter_map(|el| {
            let stop = el
                .attr("offset")
                .and_then(|raw| length(raw, 1.0))
                .unwrap_or(0.0)
                .clamp(previous, 1.0);
            previous = stop;
            let color = extract_style_or_attr(&el.attrs, "stop-color");
            let mut rgba = match color.as_deref() {
                Some(value) if value.eq_ignore_ascii_case("transparent") => [0, 0, 0, 0],
                Some(value) => {
                    parse_svg_color(value).and_then(|v| parse_hex_rgba8(&v, HexOptions::LENIENT))?
                }
                None => [0, 0, 0, 255],
            };
            rgba[3] = (f32::from(rgba[3]) * opacity(&el.attrs, "stop-opacity").unwrap_or(1.0))
                .round() as u8;
            Some((stop, rgba))
        })
        .collect()
}

pub(super) fn hex([r, g, b, a]: [u8; 4]) -> String {
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placed_geometry_preserves_iso_color_lines_after_nonuniform_affine() {
        let map = DAffine2::from_cols_array(&[1.3, 0.25, 0.7, 0.85, -32.0, 13.0]);
        let a = DVec2::new(0.1, -8.5);
        let v = DVec2::new(38.0, 13.0);
        let bounds = DocRect {
            x: -40.0,
            y: 6.0,
            w: 124.0,
            h: 39.0,
        };
        let (angle, box_geometry) =
            placed_geometry(map, a, v, bounds, SvgLinearPlacement::SvgAppearance).unwrap();
        let (sin, cos) = angle.to_radians().sin_cos();
        let orth = DVec2::new(-v.y, v.x);
        for (t, side) in [
            (-0.1, 0.45),
            (0.0, 0.0),
            (0.4, -0.8),
            (0.9, 0.13),
            (1.3, -0.55),
        ] {
            let p = map.transform_point2(a + t * v + side * orth);
            let q = (p - DVec2::new(bounds.x, bounds.y)) / DVec2::new(bounds.w, bounds.h);
            let actual = 0.5
                + (q - DVec2::from_array(box_geometry.center)).dot(DVec2::new(sin, -cos))
                    / box_geometry.length;
            assert!((actual - t).abs() < 1e-12, "{p:?}: {actual} != {t}");
        }
    }
}
