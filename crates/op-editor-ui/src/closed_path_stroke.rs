//! A closed stroke keeps its original dash measure when aligned to either
//! side. The stem is clipped to that side; caps shift without doubling.

use std::fmt::Write as _;

use glam::DVec2;

use crate::layout_scene::{NodeKind, SceneNode, SceneStroke, SceneStrokeAlign};
use crate::render_backend::{PathStrokeCap, PathStrokeJoin, PatternedPath, StrokePattern};
use crate::{ImageBlendMode, Point2D, Rect, RenderBackend};

const MAX_DASH_RANGES: usize = 4096;
const MAX_SIDE_TESTS: usize = 2_000_000;

pub(crate) fn is_sided(node: &SceneNode, stroke: SceneStroke) -> bool {
    matches!(node.kind, NodeKind::Path)
        && stroke.align != SceneStrokeAlign::Center
        && stroke.width.is_finite()
        && stroke.width > 0.0
        && stroke.width < f32::MAX / 8.0
        && stroke
            .sides
            .is_none_or(|sides| sides.iter().all(|w| *w == stroke.width))
}

pub(crate) struct AlignedPathStroke {
    pub outside: bool,
    pub stem: StrokePattern,
    pub caps: Option<Caps>,
    pub width: f32,
}

pub(crate) struct Caps {
    pub d: String,
    pub bounds: Rect,
}

impl AlignedPathStroke {
    pub fn new(node: &SceneNode, stroke: SceneStroke, d: &str, size: Point2D) -> Option<Self> {
        if !is_sided(node, stroke)
            || !size.is_finite()
            || size.min_element() <= 0.0001
            || !op_editor_core::svg_path_has_closed_contours(d)
        {
            return None;
        }
        let fallback = StrokePattern::solid(PathStrokeCap::Butt, PathStrokeJoin::Round);
        let pattern = node.stroke_pattern.as_ref().unwrap_or(&fallback);
        let outside = stroke.align == SceneStrokeAlign::Outside;
        let caps = if pattern.cap != PathStrokeCap::Butt && !pattern.intervals().is_empty() {
            cap_geometry(d, size, pattern, stroke.width, outside, node.even_odd_fill)?
        } else {
            None
        };
        let mut stem = pattern.clone();
        stem.cap = PathStrokeCap::Butt;
        Some(Self {
            outside,
            stem,
            caps,
            width: stroke.width,
        })
    }

    pub fn paint(
        &self,
        backend: &mut dyn RenderBackend,
        node: &SceneNode,
        stroke: SceneStroke,
        d: &str,
        rect: Rect,
        zoom: f32,
    ) -> bool {
        let mut color = stroke.color;
        let composite = self.caps.is_some() && color.a < 1.0;
        if composite {
            // Composite the joined stem and caps once, not as independent
            // translucent paints where their silhouettes intersect.
            let pad = Point2D::splat(paint_padding(self.width, self.stem.join) * zoom);
            backend.push_composite_layer(
                Rect {
                    origin: rect.origin - pad,
                    size: rect.size + 2.0 * pad,
                },
                color.a,
                ImageBlendMode::Normal,
            );
            color = color.with_alpha(1.0);
        }
        backend.save();
        let clipped = backend.try_clip_svg_path_in_rect(d, rect, node.even_odd_fill, self.outside);
        if clipped {
            backend.stroke_patterned_path(PatternedPath {
                d,
                rect,
                color,
                width: 2.0 * self.width * zoom,
                scale: zoom,
                pattern: &self.stem,
            });
            if let Some(caps) = &self.caps {
                backend.fill_svg_path_in_rect_with_fill_rule(
                    &caps.d,
                    Rect {
                        origin: rect.origin + caps.bounds.origin * zoom,
                        size: caps.bounds.size * zoom,
                    },
                    color,
                    false,
                );
            }
        }
        backend.restore();
        if composite {
            backend.restore();
        }
        clipped
    }
}

// Skia and SVG use a miter limit of four for these strokes.
pub(crate) fn paint_padding(width: f32, join: PathStrokeJoin) -> f32 {
    if join == PathStrokeJoin::Miter {
        width * 4.0
    } else {
        width
    }
}

struct Edge {
    from: DVec2,
    to: DVec2,
    tangent: DVec2,
    start: f64,
    end: f64,
}

fn edges(points: &[DVec2], origin: DVec2, scale: DVec2) -> Vec<Edge> {
    let mut distance = 0.0;
    let mut edges = Vec::with_capacity(points.len());
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let from = (*a - origin) * scale;
        let to = (*b - origin) * scale;
        let delta = to - from;
        let length = delta.length();
        if length <= 1e-9 || !length.is_finite() {
            continue;
        }
        edges.push(Edge {
            from,
            to,
            tangent: delta / length,
            start: distance,
            end: distance + length,
        });
        distance += length;
    }
    edges
}

fn dash_ranges(pattern: &StrokePattern, length: f64, budget: usize) -> Option<Vec<[f64; 2]>> {
    let mut ranges: Vec<[f64; 2]> = Vec::new();
    let mut cursor = -f64::from(pattern.phase());
    // Bound work even where zero gaps merge every range into a single dash.
    let mut visited = 0;
    while cursor < length {
        let previous = cursor;
        for pair in pattern.intervals().chunks_exact(2) {
            if cursor >= length {
                break;
            }
            visited += 1;
            if visited > budget {
                return None;
            }
            let end = cursor + f64::from(pair[0]);
            if end > 0.0 || (cursor == 0.0 && end == 0.0) {
                let first = cursor.max(0.0);
                let last = end.min(length);
                if let Some(range) = ranges.last_mut().filter(|r| r[1] >= first) {
                    range[1] = last;
                } else {
                    ranges.push([first, last]);
                }
            }
            cursor = end + f64::from(pair[1]);
        }
        if cursor <= previous {
            return None;
        }
    }
    Some(ranges)
}

fn filled_at(contours: &[Vec<Edge>], p: DVec2, even_odd: bool) -> bool {
    let mut winding = 0i32;
    for edge in contours.iter().flatten() {
        let (a, b) = (edge.from, edge.to);
        if (a.y > p.y) == (b.y > p.y) {
            continue;
        }
        let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
        if x > p.x {
            winding += if b.y > a.y { 1 } else { -1 };
        }
    }
    if even_odd {
        winding % 2 != 0
    } else {
        winding != 0
    }
}

fn endpoint(
    contours: &[Vec<Edge>],
    contour: &[Edge],
    distance: f64,
    start: bool,
    even_odd: bool,
    normal_offset: f64,
) -> Option<(DVec2, DVec2)> {
    let i = contour.partition_point(|edge| {
        if start {
            edge.end <= distance
        } else {
            edge.end < distance
        }
    });
    let edge = contour.get(i)?;
    let offset = distance - edge.start;
    let length = edge.end - edge.start;
    let step = (length * 0.001).min(0.001);
    let normal = DVec2::new(-edge.tangent.y, edge.tangent.x);
    let probe = edge.from + edge.tangent * offset.clamp(step * 4.0, length - step * 4.0);
    let left = filled_at(contours, probe + normal * step, even_odd);
    let right = filled_at(contours, probe - normal * step, even_odd);
    if left == right {
        // A contour fully overlapped by the same winding is not an edge
        // of the filled silhouette. The clipped stem still handles it.
        return None;
    }
    let shift = if left { normal_offset } else { -normal_offset };
    Some((
        edge.from + offset * edge.tangent + shift * normal,
        edge.tangent,
    ))
}

fn cap_geometry(
    d: &str,
    size: Point2D,
    pattern: &StrokePattern,
    width: f32,
    outside: bool,
    even_odd: bool,
) -> Option<Option<Caps>> {
    let outline = op_editor_core::svg_path_outline(d)?;
    let [x, y, w, h] = outline.bounds;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let scale = size.as_dvec2() / DVec2::new(w, h);
    let contours: Vec<_> = outline
        .contours
        .iter()
        .map(|(p, _)| edges(p, DVec2::new(x, y), scale))
        .collect();
    let edge_count = contours.iter().map(Vec::len).sum::<usize>();
    let mut budget = MAX_DASH_RANGES.min(MAX_SIDE_TESTS / edge_count.max(1));
    let radius = f64::from(width * 0.5);
    let normal_offset = if outside { -radius } else { radius };
    let mut glyphs = CapGlyphs::new();
    for contour in &contours {
        let Some(last) = contour.last() else { continue };
        let ranges = dash_ranges(pattern, last.end, budget)?;
        budget -= ranges.len();
        let wraps = ranges.first().is_some_and(|r| r[0] == 0.0)
            && ranges.last().is_some_and(|r| r[1] == last.end);
        for [begin, end] in ranges {
            for (distance, start) in [(begin, true), (end, false)] {
                if wraps && ((start && distance == 0.0) || (!start && distance == last.end)) {
                    continue;
                }
                if let Some((center, tangent)) =
                    endpoint(&contours, contour, distance, start, even_odd, normal_offset)
                {
                    glyphs.append(center, tangent, radius, pattern.cap);
                }
            }
        }
    }
    Some(glyphs.finish())
}

struct CapGlyphs {
    d: String,
    min: DVec2,
    max: DVec2,
}

impl CapGlyphs {
    fn new() -> Self {
        Self {
            d: String::new(),
            min: DVec2::splat(f64::INFINITY),
            max: DVec2::splat(f64::NEG_INFINITY),
        }
    }

    fn include(&mut self, p: DVec2) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    fn append(&mut self, p: DVec2, tangent: DVec2, r: f64, cap: PathStrokeCap) {
        if cap == PathStrokeCap::Round {
            let (left, right) = (p.x - r, p.x + r);
            let y = p.y;
            let _ = write!(
                self.d,
                "M{right:.6} {y:.6}A{r:.6} {r:.6} 0 0 1 {left:.6} {y:.6}A{r:.6} {r:.6} 0 0 1 {right:.6} {y:.6}Z"
            );
            self.include(p - r);
            self.include(p + r);
        } else {
            let t = tangent * r;
            let n = DVec2::new(-t.y, t.x);
            for (i, p) in [p - t - n, p + t - n, p + t + n, p - t + n]
                .into_iter()
                .enumerate()
            {
                let ch = if i == 0 { 'M' } else { 'L' };
                let _ = write!(self.d, "{ch}{:.6} {:.6}", p.x, p.y);
                self.include(p);
            }
            self.d.push('Z');
        }
    }

    fn finish(self) -> Option<Caps> {
        (!self.d.is_empty()).then(|| Caps {
            d: self.d,
            bounds: Rect {
                origin: self.min.as_vec2(),
                size: (self.max - self.min).as_vec2(),
            },
        })
    }
}
