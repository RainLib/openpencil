//! Local SVG linear paint servers as editable gradient fills. Resolve their
//! SVG coordinate system before fitting the editor's angle/stop representation.

use glam::{DAffine2, DVec2};
use jian_ops_schema::style::{GradientStop, LinearGradientBody};
use op_util::hex_color::{parse_hex_rgba8, HexOptions};
use std::collections::HashMap;

use super::affine::{length, transform};
use super::{extract_style_or_attr, opacity, parse_svg_color, solid_fill, PenFill, SvgTree};
use crate::geometry::DocRect;

#[derive(Default)]
pub(super) struct Gradients<'a>(HashMap<&'a str, &'a SvgTree>);

impl<'a> Gradients<'a> {
    pub fn from_tree(tree: &'a [SvgTree]) -> Self {
        let mut out = Self::default();
        out.collect(tree);
        out
    }

    fn collect(&mut self, tree: &'a [SvgTree]) {
        for el in tree {
            if el.tag == "lineargradient" {
                if let Some(id) = el.attr("id") {
                    self.0.entry(id).or_insert(el);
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
        let mut el = *self.0.get(local_reference(raw)?.0)?;
        let mut chain = vec![el];
        while let Some(next) = el
            .attr("href")
            .or_else(|| el.attr("xlink:href"))
            .and_then(|href| href.strip_prefix('#'))
            .and_then(|id| self.0.get(id))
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
        if !map.is_finite() || map.matrix2.determinant() == 0.0 {
            return None;
        }
        // t(p) is a covector. Mapping endpoints alone would tilt the
        // iso-colour lines incorrectly after a skew or nonuniform scale.
        let g = map.matrix2.inverse().transpose() * (v / v.length_squared());
        let dir = g.try_normalize()?;
        let dims = DVec2::new(painted.w, painted.h);
        let centre = DVec2::new(painted.x, painted.y) + dims * 0.5;
        // Both canvas backends place native angle endpoints on the bounding
        // ellipse. Invert that per-axis scaling before choosing the angle.
        let unscaled = dir / dims;
        let angle = (90.0 + unscaled.y.atan2(unscaled.x).to_degrees()).rem_euclid(360.0);
        let radius = 0.5 / unscaled.length();
        let mid = g.dot(centre - map.transform_point2(a));
        let half = radius * g.length();
        let (lo, hi) = (mid - half, mid + half);
        if !lo.is_finite() || !hi.is_finite() || lo >= hi {
            return None;
        }
        let stops = fit_stops(&stops, lo, hi);
        Some(PenFill::LinearGradient(LinearGradientBody {
            angle: Some(f64::from(angle as f32)),
            box_geometry: None,
            stops,
            explain: None,
            opacity,
            blend_mode: None,
        }))
    }
}

/// Only a fragment is a local paint server. Never resolve a file or URL.
pub(super) fn local_reference(raw: &str) -> Option<(&str, &str)> {
    let body = raw.trim().strip_prefix("url(")?;
    let (fragment, fallback) = body.split_once(')')?;
    let fragment = fragment.trim().trim_matches(['\"', '\'']);
    Some((fragment.strip_prefix('#')?, fallback.trim()))
}

type Stops = Vec<(f64, [u8; 4])>;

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
                Some("transparent") => [0, 0, 0, 0],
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

fn fit_stops(stops: &[(f64, [u8; 4])], lo: f64, hi: f64) -> Vec<GradientStop> {
    let edge = |t| {
        let end = stops.partition_point(|(pos, _)| *pos <= t);
        if end == 0 {
            return stops[0].1;
        }
        if end == stops.len() {
            return stops[end - 1].1;
        }
        let (ta, a) = stops[end - 1];
        let (tb, b) = stops[end];
        let f = (t - ta) / (tb - ta);
        let alpha = f64::from(a[3]) * (1.0 - f) + f64::from(b[3]) * f;
        if alpha <= 0.0 {
            return [0; 4];
        }
        let mut c = [0, 0, 0, alpha.round() as u8];
        for i in 0..3 {
            c[i] = ((f64::from(a[3]) * f64::from(a[i]) * (1.0 - f)
                + f64::from(b[3]) * f64::from(b[i]) * f)
                / alpha)
                .round() as u8;
        }
        c
    };
    let gradient_stop = |offset, color| GradientStop {
        offset,
        color: hex(color),
    };
    let eps = 1e-8 * (hi - lo);
    let mut out = Vec::new();
    if !stops.iter().any(|(pos, _)| (*pos - lo).abs() <= eps) {
        out.push(gradient_stop(0.0, edge(lo)));
    }
    out.extend(stops.iter().filter_map(|&(pos, color)| {
        (pos >= lo - eps && pos <= hi + eps)
            .then(|| gradient_stop(((pos - lo) / (hi - lo)).clamp(0.0, 1.0) as f32, color))
    }));
    if !stops.iter().any(|(pos, _)| (*pos - hi).abs() <= eps) {
        out.push(gradient_stop(1.0, edge(hi)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_linear_paint_adds_only_the_needed_padded_edges() {
        let colors = [(0.0, [0, 0, 0, 255]), (1.0, [255, 255, 255, 255])];
        let fitted = fit_stops(&colors, -0.5, 1.5);
        assert_eq!(
            fitted.iter().map(|s| s.offset).collect::<Vec<_>>(),
            [0.0, 0.25, 0.75, 1.0]
        );
        assert_eq!(fit_stops(&colors, 0.0, 0.5)[1].color, "#808080");
    }
}
