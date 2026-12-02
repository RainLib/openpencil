//! SVG path `d` helpers used by import.
//!
//! The editable path model stores anchors. Imported SVG paths need a
//! separate preserve-`d` path so arc commands and compound fill rules
//! keep the same visual result as the TS renderer.

#[path = "svg_path_transform.rs"]
mod affine;
pub(crate) use affine::{transform_segments, transform_svg_path};
#[path = "svg_path_arc.rs"]
mod arc;
#[path = "svg_path_outline.rs"]
mod outline;
pub use outline::{svg_path_outline, SvgOutline};
#[path = "svg_path_edit_geometry.rs"]
pub(crate) mod edit_geometry;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SvgPathBounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PathToken {
    Cmd(u8),
    Num(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Segment {
    Move(f64, f64),
    Line(f64, f64),
    HLine(f64),
    VLine(f64),
    Cubic(f64, f64, f64, f64, f64, f64),
    SmoothCubic(f64, f64, f64, f64),
    Quad(f64, f64, f64, f64),
    SmoothQuad(f64, f64),
    Arc(f64, f64, f64, f64, f64, f64, f64),
    Close,
}

/// Convert any supported relative commands to absolute commands,
/// compute the path bounds, then shift absolute coordinates so
/// the path is local to its own bbox origin.
#[cfg(test)]
pub(crate) fn localize_svg_path(d: &str) -> Option<(String, SvgPathBounds)> {
    let segments = absolute_segments(d)?;
    localize_segments(&segments)
}

fn localize_segments(segments: &[Segment]) -> Option<(String, SvgPathBounds)> {
    let tight = segment_bounds(segments)?;
    let bounds = SvgPathBounds {
        w: if tight.w > 0.0 { tight.w } else { 1.0 },
        h: if tight.h > 0.0 { tight.h } else { 1.0 },
        ..tight
    };
    let local = serialize_local_segments(segments, bounds.x, bounds.y);
    Some((local, bounds))
}

pub(crate) fn svg_path_bounds(d: &str) -> Option<SvgPathBounds> {
    segment_bounds(&absolute_segments(d)?)
}

pub(crate) fn has_closed_contours(d: &str) -> bool {
    if !d.contains(['z', 'Z']) {
        return false;
    }
    let Some(segments) = absolute_segments(d) else {
        return false;
    };
    let mut drawing = false;
    let mut closed = false;
    for segment in segments {
        match segment {
            Segment::Move(..) if drawing => return false,
            Segment::Move(..) => {}
            Segment::Close => {
                closed |= drawing;
                drawing = false;
            }
            _ => drawing = true,
        }
    }
    closed && !drawing
}

pub(crate) fn fit_path_data(d: &str, size: [f32; 2]) -> Option<String> {
    let mut segments = absolute_segments(d)?;
    let bounds = segment_bounds(&segments)?;
    let [w, h] = size.map(f64::from);
    if bounds.w <= 0.0 || bounds.h <= 0.0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let scale = glam::DVec2::new(w / bounds.w, h / bounds.h);
    if !scale.is_finite() {
        return None;
    }
    transform_segments(&mut segments, glam::DAffine2::from_scale(scale)).map(|(d, _)| d)
}

pub(crate) fn single_segment(d: &str) -> Option<[crate::Point2D; 2]> {
    use PathToken::{Cmd, Num};

    let tokens = tokenize_path_impl(d, true)?;
    let [Cmd(b'M' | b'm'), Num(x), Num(y), Cmd(line @ (b'L' | b'l')), Num(u), Num(v)] =
        tokens.as_slice()
    else {
        return None;
    };
    let (u, v) = abs_pt(line.is_ascii_lowercase(), *x, *y, *u, *v);
    let from = crate::Point2D::new(*x as f32, *y as f32);
    let to = crate::Point2D::new(u as f32, v as f32);
    (from.is_finite() && to.is_finite() && from != to).then_some([from, to])
}

fn absolute_segments(d: &str) -> Option<Vec<Segment>> {
    segments_from_tokens(&tokenize_path(d))
}

fn segments_from_tokens(tokens: &[PathToken]) -> Option<Vec<Segment>> {
    if tokens.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    let mut ti = 0usize;
    let mut cmd = b' ';
    let (mut cx, mut cy) = (0.0f64, 0.0f64);
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    while ti < tokens.len() {
        if let PathToken::Cmd(c) = tokens[ti] {
            cmd = c;
            ti += 1;
        }
        let rel = cmd.is_ascii_lowercase();
        let up = cmd.to_ascii_uppercase();
        let need = match up {
            b'M' | b'L' | b'T' => 2,
            b'H' | b'V' => 1,
            b'C' => 6,
            b'S' | b'Q' => 4,
            b'A' => 7,
            b'Z' => 0,
            _ => return None,
        };
        if up == b'Z' {
            out.push(Segment::Close);
            cx = sx;
            cy = sy;
            cmd = b' ';
            continue;
        }
        let mut args = [0.0f64; 7];
        let mut got = 0usize;
        while got < need && ti < tokens.len() {
            if let PathToken::Num(n) = tokens[ti] {
                args[got] = n;
                got += 1;
                ti += 1;
            } else {
                break;
            }
        }
        if got < need {
            return None;
        }
        match up {
            b'M' => {
                let (x, y) = abs_pt(rel, cx, cy, args[0], args[1]);
                out.push(Segment::Move(x, y));
                cx = x;
                cy = y;
                sx = x;
                sy = y;
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let (x, y) = abs_pt(rel, cx, cy, args[0], args[1]);
                out.push(Segment::Line(x, y));
                cx = x;
                cy = y;
            }
            b'H' => {
                let x = if rel { cx + args[0] } else { args[0] };
                out.push(Segment::HLine(x));
                cx = x;
            }
            b'V' => {
                let y = if rel { cy + args[0] } else { args[0] };
                out.push(Segment::VLine(y));
                cy = y;
            }
            b'C' => {
                let (x1, y1) = abs_pt(rel, cx, cy, args[0], args[1]);
                let (x2, y2) = abs_pt(rel, cx, cy, args[2], args[3]);
                let (x, y) = abs_pt(rel, cx, cy, args[4], args[5]);
                out.push(Segment::Cubic(x1, y1, x2, y2, x, y));
                cx = x;
                cy = y;
            }
            b'S' => {
                let (x2, y2) = abs_pt(rel, cx, cy, args[0], args[1]);
                let (x, y) = abs_pt(rel, cx, cy, args[2], args[3]);
                out.push(Segment::SmoothCubic(x2, y2, x, y));
                cx = x;
                cy = y;
            }
            b'Q' => {
                let (x1, y1) = abs_pt(rel, cx, cy, args[0], args[1]);
                let (x, y) = abs_pt(rel, cx, cy, args[2], args[3]);
                out.push(Segment::Quad(x1, y1, x, y));
                cx = x;
                cy = y;
            }
            b'T' => {
                let (x, y) = abs_pt(rel, cx, cy, args[0], args[1]);
                out.push(Segment::SmoothQuad(x, y));
                cx = x;
                cy = y;
            }
            b'A' => {
                let (x, y) = abs_pt(rel, cx, cy, args[5], args[6]);
                out.push(Segment::Arc(
                    args[0], args[1], args[2], args[3], args[4], x, y,
                ));
                cx = x;
                cy = y;
            }
            _ => return None,
        }
    }
    Some(out)
}

#[cfg_attr(target_arch = "wasm32", inline(never))]
fn segment_bounds(segments: &[Segment]) -> Option<SvgPathBounds> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut include = |x: f64, y: f64| {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    };
    let (mut cx, mut cy) = (0.0f64, 0.0f64);
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    let mut last_cubic_ctrl: Option<(f64, f64)> = None;
    let mut last_quad_ctrl: Option<(f64, f64)> = None;
    for seg in segments {
        match *seg {
            Segment::Move(x, y) => {
                include(x, y);
                cx = x;
                cy = y;
                sx = x;
                sy = y;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            Segment::Line(x, y) => {
                include(x, y);
                cx = x;
                cy = y;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            Segment::HLine(x) => {
                include(x, cy);
                cx = x;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            Segment::VLine(y) => {
                include(cx, y);
                cy = y;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            Segment::Cubic(x1, y1, x2, y2, x, y) => {
                include_cubic_bounds(&mut include, [(cx, cy), (x1, y1), (x2, y2), (x, y)]);
                cx = x;
                cy = y;
                last_cubic_ctrl = Some((x2, y2));
                last_quad_ctrl = None;
            }
            Segment::SmoothCubic(x2, y2, x, y) => {
                let (x1, y1) = last_cubic_ctrl
                    .map(|(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    .unwrap_or((cx, cy));
                include_cubic_bounds(&mut include, [(cx, cy), (x1, y1), (x2, y2), (x, y)]);
                cx = x;
                cy = y;
                last_cubic_ctrl = Some((x2, y2));
                last_quad_ctrl = None;
            }
            Segment::Quad(qx, qy, x, y) => {
                let (x1, y1, x2, y2) = quad_to_cubic(cx, cy, qx, qy, x, y);
                include_cubic_bounds(&mut include, [(cx, cy), (x1, y1), (x2, y2), (x, y)]);
                cx = x;
                cy = y;
                last_quad_ctrl = Some((qx, qy));
                last_cubic_ctrl = None;
            }
            Segment::SmoothQuad(x, y) => {
                let (qx, qy) = last_quad_ctrl
                    .map(|(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    .unwrap_or((cx, cy));
                let (x1, y1, x2, y2) = quad_to_cubic(cx, cy, qx, qy, x, y);
                include_cubic_bounds(&mut include, [(cx, cy), (x1, y1), (x2, y2), (x, y)]);
                cx = x;
                cy = y;
                last_quad_ctrl = Some((qx, qy));
                last_cubic_ctrl = None;
            }
            Segment::Arc(rx, ry, degrees, large, forward, x, y) => {
                use glam::DVec2;
                let arc = arc::Arc::new(
                    DVec2::new(cx, cy),
                    DVec2::new(x, y),
                    DVec2::new(rx, ry),
                    degrees,
                    large != 0.0,
                    forward != 0.0,
                );
                if let Some(arc) = arc {
                    arc.extrema(&mut include);
                }
                include(x, y);
                cx = x;
                cy = y;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            Segment::Close => {
                cx = sx;
                cy = sy;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
        }
    }
    if !min_x.is_finite() {
        return None;
    }
    Some(SvgPathBounds {
        x: min_x,
        y: min_y,
        w: max_x - min_x,
        h: max_y - min_y,
    })
}

#[cfg_attr(target_arch = "wasm32", inline(never))]
fn include_cubic_bounds(include: &mut impl FnMut(f64, f64), points: [(f64, f64); 4]) {
    let [(p0x, p0y), (p1x, p1y), (p2x, p2y), (p3x, p3y)] = points;
    include(p0x, p0y);
    include(p3x, p3y);
    for t in cubic_derivative_roots(p0x, p1x, p2x, p3x) {
        include(
            eval_cubic(p0x, p1x, p2x, p3x, t),
            eval_cubic(p0y, p1y, p2y, p3y, t),
        );
    }
    for t in cubic_derivative_roots(p0y, p1y, p2y, p3y) {
        include(
            eval_cubic(p0x, p1x, p2x, p3x, t),
            eval_cubic(p0y, p1y, p2y, p3y, t),
        );
    }
}

fn quad_to_cubic(x0: f64, y0: f64, qx: f64, qy: f64, x1: f64, y1: f64) -> (f64, f64, f64, f64) {
    (
        x0 + 2.0 / 3.0 * (qx - x0),
        y0 + 2.0 / 3.0 * (qy - y0),
        x1 + 2.0 / 3.0 * (qx - x1),
        y1 + 2.0 / 3.0 * (qy - y1),
    )
}

fn cubic_derivative_roots(p0: f64, p1: f64, p2: f64, p3: f64) -> impl Iterator<Item = f64> {
    const EPS: f64 = 1e-9;
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = -p0 + p1;
    let roots = if a.abs() <= EPS {
        if b.abs() <= EPS {
            [0.0; 2]
        } else {
            [-c / b, 0.0]
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            [0.0; 2]
        } else {
            let s = disc.sqrt();
            [(-b + s) / (2.0 * a), (-b - s) / (2.0 * a)]
        }
    };
    roots.into_iter().filter(|&t| t > 0.0 && t < 1.0)
}

fn eval_cubic(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    mt * mt * mt * p0 + 3.0 * mt * mt * t * p1 + 3.0 * mt * t * t * p2 + t * t * t * p3
}

fn serialize_local_segments(segments: &[Segment], ox: f64, oy: f64) -> String {
    serialize_segments(segments, ox, oy, push_num)
}

fn serialize_segments(
    segments: &[Segment],
    ox: f64,
    oy: f64,
    number: fn(&mut String, f64),
) -> String {
    let mut out = String::new();
    for seg in segments {
        if !out.is_empty() {
            out.push(' ');
        }
        match *seg {
            Segment::Move(x, y) => write_segment(&mut out, 'M', &[x - ox, y - oy], number),
            Segment::Line(x, y) => write_segment(&mut out, 'L', &[x - ox, y - oy], number),
            Segment::HLine(x) => write_segment(&mut out, 'H', &[x - ox], number),
            Segment::VLine(y) => write_segment(&mut out, 'V', &[y - oy], number),
            Segment::Cubic(x1, y1, x2, y2, x, y) => {
                write_segment(
                    &mut out,
                    'C',
                    &[x1 - ox, y1 - oy, x2 - ox, y2 - oy, x - ox, y - oy],
                    number,
                );
            }
            Segment::SmoothCubic(x2, y2, x, y) => {
                write_segment(&mut out, 'S', &[x2 - ox, y2 - oy, x - ox, y - oy], number);
            }
            Segment::Quad(x1, y1, x, y) => {
                write_segment(&mut out, 'Q', &[x1 - ox, y1 - oy, x - ox, y - oy], number);
            }
            Segment::SmoothQuad(x, y) => write_segment(&mut out, 'T', &[x - ox, y - oy], number),
            Segment::Arc(rx, ry, rot, large, sweep, x, y) => {
                write_segment(
                    &mut out,
                    'A',
                    &[rx, ry, rot, large, sweep, x - ox, y - oy],
                    number,
                );
            }
            Segment::Close => out.push('Z'),
        }
    }
    out
}

fn write_segment(out: &mut String, cmd: char, args: &[f64], number: fn(&mut String, f64)) {
    out.push(cmd);
    for &arg in args {
        number(out, arg);
    }
}

fn push_num(out: &mut String, n: f64) {
    use std::fmt::Write;
    out.push(' ');
    let n = if n.abs() < 1e-9 { 0.0 } else { n };
    let start = out.len();
    let _ = write!(out, "{n:.6}");
    let len = out[start..]
        .trim_end_matches('0')
        .trim_end_matches('.')
        .len();
    out.truncate(start + len);
}

fn abs_pt(rel: bool, cx: f64, cy: f64, x: f64, y: f64) -> (f64, f64) {
    if rel {
        (cx + x, cy + y)
    } else {
        (x, y)
    }
}

fn tokenize_path(d: &str) -> Vec<PathToken> {
    tokenize_path_impl(d, false).unwrap_or_default()
}

fn tokenize_path_impl(d: &str, strict: bool) -> Option<Vec<PathToken>> {
    let bytes = d.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut comma = false;
    let mut arc_arg = None;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_alphabetic() {
            if comma {
                return None;
            }
            out.push(PathToken::Cmd(c));
            arc_arg = matches!(c, b'A' | b'a').then_some(0);
            i += 1;
        } else if starts_number(c) {
            // Arc flags are single digits, not numbers. SVG permits both
            // flags and the following x coordinate to be adjacent.
            let is_arc_flag = matches!(arc_arg, Some(3 | 4));
            let numeric = if is_arc_flag {
                i += 1;
                matches!(c, b'0' | b'1').then(|| f64::from(c - b'0'))
            } else {
                take_number(d, &mut i)
            };
            if let Some(n) = numeric.filter(|n| !strict || n.is_finite()) {
                out.push(PathToken::Num(n));
                arc_arg = arc_arg.map(|n| (n + 1) % 7);
                comma = false;
            } else if strict || is_arc_flag {
                return None;
            }
        } else {
            if strict && !c.is_ascii_whitespace() {
                if c != b',' || comma || !matches!(out.last(), Some(PathToken::Num(_))) {
                    return None;
                }
                comma = true;
            }
            i += 1;
        }
    }
    (!comma).then_some(out)
}

pub(crate) fn starts_number(byte: u8) -> bool {
    matches!(byte, b'-' | b'+' | b'.' | b'0'..=b'9')
}

/// Consume one SVG number starting at a sign, digit, or decimal point.
/// A malformed numeric token still advances so relaxed import cannot stall.
#[cfg_attr(target_arch = "wasm32", inline(never))]
pub(crate) fn take_number(input: &str, cursor: &mut usize) -> Option<f64> {
    let bytes = input.as_bytes();
    let start = *cursor;
    let mut i = start + 1;
    let mut seen_dot = bytes[start] == b'.';
    let mut seen_exp = false;
    while let Some(&byte) = bytes.get(i) {
        match byte {
            b'0'..=b'9' => i += 1,
            b'.' if !seen_dot && !seen_exp => {
                seen_dot = true;
                i += 1;
            }
            b'e' | b'E' if !seen_exp => {
                seen_exp = true;
                i += 1;
                if matches!(bytes.get(i), Some(b'-' | b'+')) {
                    i += 1;
                }
            }
            _ => break,
        }
    }
    *cursor = i;
    input[start..i].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::localize_svg_path;

    #[test]
    fn preserves_arc_and_compound_moves() {
        let (d, bounds) = localize_svg_path("M10 50 A40 40 0 0 1 90 50 Z M5 5 H15").expect("path");
        assert!(d.contains('A'));
        assert_eq!(d.matches('M').count(), 2);
        assert_eq!(bounds.x, 5.0);
        assert_eq!(bounds.y, 5.0);
    }

    #[test]
    fn compact_arc_flags_and_repeated_relative_arcs_match_expanded_paths() {
        let expected = localize_svg_path("M5 10 a4 4 0 0 1 10 0 a4 4 0 0 1 -10 0 z").unwrap();
        assert_eq!(
            localize_svg_path("M5 10a4 4 0 0110 0 4 4 0 01-10 0z"),
            Some(expected)
        );
        assert_eq!(
            localize_svg_path("M5 10 A4 4 0 01.5 5"),
            localize_svg_path("M5 10 A4 4 0 0 1 .5 5")
        );
        assert!(localize_svg_path("M5 10 A4 4 0 0210 0").is_none());
    }

    #[test]
    fn cap_projection_reads_only_well_formed_explicit_move_and_line() {
        use crate::Point2D;

        assert_eq!(
            super::single_segment("M12 -5L154 -5"),
            Some([Point2D::new(12., -5.), Point2D::new(154., -5.)])
        );
        assert_eq!(
            super::single_segment("m12,-5 l142 0"),
            super::single_segment("M12 -5L154 -5")
        );
        for d in [
            "M0 0, L2 3",
            "M0,,0 L2 3",
            "M0 0 L2 3,",
            "M0 0 2 3",
            "M0 0 H2",
            "M0 0L2 3Z",
            "M0 0L2 3L3 1",
            "M0 0L0 0",
            "M0 0L2 $3",
        ] {
            assert!(super::single_segment(d).is_none(), "{d}");
        }
    }
}
