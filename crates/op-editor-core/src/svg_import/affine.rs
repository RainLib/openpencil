//! SVG viewport and transform lists, in the same document-pixel space as the
//! editable geometry. Composition order follows SVG 2's CTM multiplication.

use glam::{DAffine2, DMat2, DVec2};

use super::scan_numbers;
use crate::geometry::DocRect;

pub(super) struct Viewport {
    pub world: DAffine2,
    pub user_size: DVec2,
    pub frame_size: DVec2,
}

pub(super) fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

pub(super) fn length(raw: &str, percent_base: f64) -> Option<f64> {
    let raw = raw.trim();
    let value = if let Some(n) = raw.strip_suffix('%') {
        n.parse::<f64>().ok()? * percent_base / 100.0
    } else if let Some(n) = raw.strip_suffix("px") {
        n.parse().ok()?
    } else {
        raw.parse().ok()?
    };
    value.is_finite().then_some(value)
}

pub(super) fn root_viewport(
    attrs: &[(String, String)],
    offset: (f64, f64),
    limit: Option<f64>,
) -> Option<Viewport> {
    let args = attr(attrs, "viewbox").map(scan_numbers);
    let view = match args.as_deref() {
        Some([x, y, w, h]) if w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0 => {
            Some((DVec2::new(*x, *y), DVec2::new(*w, *h)))
        }
        _ => None,
    };
    let natural = view.map_or(DVec2::splat(100.0), |(_, size)| size);
    let width = attr(attrs, "width").and_then(|n| length(n, natural.x));
    let height = attr(attrs, "height").and_then(|n| length(n, natural.y));
    let viewport = match (width, height, view.is_some()) {
        (Some(w), None, true) => natural * (w / natural.x),
        (None, Some(h), true) => natural * (h / natural.y),
        _ => DVec2::new(width.unwrap_or(natural.x), height.unwrap_or(natural.y)),
    };
    if !viewport.is_finite() || viewport.min_element() <= 0.0 {
        return None;
    }
    let origin = DVec2::new(offset.0, offset.1);
    let cap = limit.map_or(1.0, |limit| (limit / viewport.max_element()).min(1.0));
    let mut scale = DVec2::splat(cap);
    let mut shift = origin;
    let size = view.map_or(viewport, |(_, size)| size);
    if let Some((view_origin, view_size)) = view {
        let aspect = attr(attrs, "preserveaspectratio").unwrap_or("xMidYMid");
        let mut tokens = aspect.split_ascii_whitespace();
        let mut align = tokens.next().unwrap_or("xMidYMid");
        if align == "defer" {
            align = tokens.next().unwrap_or("xMidYMid");
        }
        let dimensions = viewport * cap;
        scale = dimensions / view_size;
        if align != "none" {
            let slice = tokens.next() == Some("slice");
            scale = DVec2::splat(if slice {
                scale.max_element()
            } else {
                scale.min_element()
            });
            let axis = |min, max| {
                if min {
                    0.0
                } else if max {
                    1.0
                } else {
                    0.5
                }
            };
            let anchor = DVec2::new(
                axis(align.starts_with("xMin"), align.starts_with("xMax")),
                axis(align.ends_with("YMin"), align.ends_with("YMax")),
            );
            shift += (dimensions - view_size * scale) * anchor;
        }
        shift -= view_origin * scale;
    }
    let world = DAffine2::from_scale_angle_translation(scale, 0.0, shift);
    world.is_finite().then_some(Viewport {
        world,
        user_size: size,
        frame_size: viewport * cap,
    })
}

/// Invalid presentation attributes have no transform. A valid transform can
/// be singular; callers then skip the collapsed geometry instead.
pub(super) fn transform(raw: Option<&str>) -> DAffine2 {
    raw.and_then(parse_transform).unwrap_or(DAffine2::IDENTITY)
}

fn parse_transform(mut raw: &str) -> Option<DAffine2> {
    let mut out = DAffine2::IDENTITY;
    loop {
        raw = raw.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        if raw.is_empty() {
            return out.is_finite().then_some(out);
        }
        let (name, after) = raw.split_once('(')?;
        let (args, tail) = after.split_once(')')?;
        if !args
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_whitespace() || b".,+eE-".contains(&b))
        {
            return None;
        }
        let n = scan_numbers(args);
        let next = match (name.trim(), n.as_slice()) {
            ("matrix", [a, b, c, d, e, f]) => DAffine2::from_mat2_translation(
                DMat2::from_cols(DVec2::new(*a, *b), DVec2::new(*c, *d)),
                DVec2::new(*e, *f),
            ),
            ("translate", [x]) => DAffine2::from_translation(DVec2::new(*x, 0.0)),
            ("translate", [x, y]) => DAffine2::from_translation(DVec2::new(*x, *y)),
            ("scale", [x]) => DAffine2::from_scale(DVec2::splat(*x)),
            ("scale", [x, y]) => DAffine2::from_scale(DVec2::new(*x, *y)),
            ("rotate", [angle]) => DAffine2::from_angle(angle.to_radians()),
            ("rotate", [angle, x, y]) => {
                let centre = DVec2::new(*x, *y);
                let rotation = DMat2::from_angle(angle.to_radians());
                DAffine2::from_mat2_translation(rotation, centre - rotation * centre)
            }
            ("skewX", [v]) => DAffine2::from_mat2(DMat2::from_cols(
                DVec2::X,
                DVec2::new(v.to_radians().tan(), 1.0),
            )),
            ("skewY", [v]) => DAffine2::from_mat2(DMat2::from_cols(
                DVec2::new(1.0, v.to_radians().tan()),
                DVec2::Y,
            )),
            _ => return None,
        };
        out *= next;
        raw = tail;
    }
}

pub(super) fn axis_aligned(matrix: DMat2) -> bool {
    matrix.x_axis.y.abs() < 1.0e-10 && matrix.y_axis.x.abs() < 1.0e-10
}

pub(super) fn map_rect(rect: DocRect, world: DAffine2) -> DocRect {
    let corners = [
        DVec2::new(rect.x, rect.y),
        DVec2::new(rect.x + rect.w, rect.y),
        DVec2::new(rect.x, rect.y + rect.h),
        DVec2::new(rect.x + rect.w, rect.y + rect.h),
    ]
    .map(|p| world.transform_point2(p));
    let lo = corners.into_iter().reduce(DVec2::min).unwrap();
    let hi = corners.into_iter().reduce(DVec2::max).unwrap();
    DocRect {
        x: lo.x,
        y: lo.y,
        w: hi.x - lo.x,
        h: hi.y - lo.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_and_pivot_follow_the_svg_order() {
        let a = parse_transform("translate(20 10) rotate(90 2 3) scale(2)").unwrap();
        let p = a.transform_point2(DVec2::new(2.0, 4.0));
        assert!(p.abs_diff_eq(DVec2::new(17.0, 15.0), 1e-9));
    }

    #[test]
    fn meet_centres_non_zero_origin_and_none_keeps_independent_axes() {
        let mut attrs = vec![
            ("viewbox".into(), "50 25 100 100".into()),
            ("width".into(), "200".into()),
            ("height".into(), "100".into()),
        ];
        let a = root_viewport(&attrs, (5.0, 7.0), None).unwrap();
        let start = DVec2::new(50.0, 25.0);
        assert_eq!(a.world.transform_point2(start), DVec2::new(55.0, 7.0));
        attrs.push(("preserveaspectratio".into(), "none".into()));
        let a = root_viewport(&attrs, (5.0, 7.0), None).unwrap();
        assert_eq!(a.world.transform_point2(start), DVec2::new(5.0, 7.0));
        assert_eq!(
            a.world.transform_point2(start + DVec2::new(100.0, 100.0)),
            DVec2::new(205.0, 107.0)
        );
    }
}
