//! Draw editable dash geometry through the same path seam on both hosts.

use std::fmt::Write as _;

use crate::closed_path_stroke::{is_sided, AlignedPathStroke};
use crate::layout_scene::{SceneNode, SceneStroke};
use crate::rect_dash_fit::FittedRectStroke;
use crate::render_backend::PatternedPath;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect};

fn enabled(node: &SceneNode, stroke: SceneStroke, zoom: f32) -> bool {
    zoom.is_finite()
        && zoom > 0.0
        && stroke.width.is_finite()
        && stroke.width > 0.0
        && node.stroke_pattern.is_some()
        && stroke
            .sides
            .is_none_or(|sides| sides.iter().all(|w| *w == stroke.width))
}

pub(super) fn paint_path(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    d: &str,
    rect: Rect,
    zoom: f32,
    stroke: SceneStroke,
) -> bool {
    if zoom.is_finite()
        && zoom > 0.0
        && AlignedPathStroke::new(node, stroke, d, rect.size / zoom)
            .is_some_and(|aligned| aligned.paint(cx.backend, node, stroke, d, rect, zoom))
    {
        return true;
    }
    let Some(pattern) = node
        .stroke_pattern
        .as_ref()
        .filter(|_| enabled(node, stroke, zoom))
    else {
        return false;
    };
    cx.backend.stroke_patterned_path(PatternedPath {
        d,
        rect,
        color: stroke.color,
        width: stroke.width * zoom,
        scale: zoom,
        pattern,
    });
    true
}

pub(super) fn paint_rect(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    rect: Rect,
    radii: [f32; 4],
    zoom: f32,
    stroke: SceneStroke,
) -> bool {
    if !enabled(node, stroke, zoom) || rect.size.min_element() <= 0.0 {
        return false;
    }
    if FittedRectStroke::for_opted_in_box(node)
        .is_some_and(|fit| fit.paint(cx.backend, rect.origin, zoom, stroke.color))
    {
        return true;
    }
    let w = rect.size.x / zoom;
    let h = rect.size.y / zoom;
    let [tl, tr, br, bl] = radii.map(|radius| (radius / zoom).max(0.0).min(w.min(h) / 2.0));
    let mut d = format!("M{tl} 0H{}", w - tr);
    append_corner(&mut d, tr, w, tr);
    let _ = write!(d, "V{}", h - br);
    append_corner(&mut d, br, w - br, h);
    let _ = write!(d, "H{bl}");
    append_corner(&mut d, bl, 0.0, h - bl);
    let _ = write!(d, "V{tl}");
    append_corner(&mut d, tl, tl, 0.0);
    d.push('Z');
    paint_path(cx, node, &d, rect, zoom, stroke)
}

fn append_corner(d: &mut String, radius: f32, x: f32, y: f32) {
    if radius > 0.0 {
        let _ = write!(d, "A{radius} {radius} 0 0 1 {x} {y}");
    }
}

pub(super) fn paint_oval(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    rect: Rect,
    zoom: f32,
    stroke: SceneStroke,
) -> bool {
    if !enabled(node, stroke, zoom) || rect.size.min_element() <= 0.0 {
        return false;
    }
    let rx = rect.size.x / (2.0 * zoom);
    let ry = rect.size.y / (2.0 * zoom);
    let right = rx * 2.0;
    // As in SVG, a full oval starts at 3 o'clock and travels clockwise.
    let d = format!("M{right} {ry}A{rx} {ry} 0 0 1 0 {ry}A{rx} {ry} 0 0 1 {right} {ry}Z");
    paint_path(cx, node, &d, rect, zoom, stroke)
}

pub(super) fn paint_polyline(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    points: &[Point2D],
    closed: bool,
    zoom: f32,
    stroke: SceneStroke,
) -> bool {
    if points.len() < 2
        || !zoom.is_finite()
        || zoom <= 0.0
        || !(enabled(node, stroke, zoom) || closed && is_sided(node, stroke))
    {
        return false;
    }
    let (min, max) = points.iter().fold((points[0], points[0]), |(min, max), p| {
        (min.min(*p), max.max(*p))
    });
    let size = max - min;
    let mut d = String::new();
    for (index, point) in points.iter().enumerate() {
        let local = (*point - min) / zoom;
        let command = if index == 0 { 'M' } else { 'L' };
        let _ = write!(d, "{command}{} {}", local.x, local.y);
    }
    if closed {
        d.push('Z');
    }
    paint_path(cx, node, &d, Rect { origin: min, size }, zoom, stroke)
}
