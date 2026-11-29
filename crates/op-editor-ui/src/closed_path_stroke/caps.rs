//! Construct caps from the authored dash phase and the closed contour.

use std::fmt::Write as _;

use glam::DVec2;

use super::{Caps, Point2D, Rect};
use crate::layout_scene::SceneStrokeAlign;
use crate::render_backend::{PathStrokeCap, StrokePattern};

const MAX_DASH_RANGES: usize = 4096;
const MAX_SIDE_TESTS: usize = 2_000_000;

#[derive(Default)]
pub(crate) struct Parts {
    pub glyphs: Option<Caps>,
    pub turns: Option<Caps>,
}

struct Edge {
    from: DVec2,
    to: DVec2,
    tangent: DVec2,
    start: f64,
    end: f64,
}

struct DashTip {
    edge: usize,
    offset: f64,
    at: DVec2,
    shifted: DVec2,
    start: bool,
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
) -> Option<DashTip> {
    let i = contour.partition_point(|edge| {
        if start {
            edge.end <= distance
        } else {
            edge.end < distance
        }
    });
    let edge = contour.get(i)?;
    let offset = distance - edge.start;
    let at = edge.from + offset * edge.tangent;
    if normal_offset == 0.0 {
        return Some(DashTip {
            edge: i,
            offset,
            at,
            shifted: at,
            start,
        });
    }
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
    Some(DashTip {
        edge: i,
        offset,
        at,
        shifted: at + shift * normal,
        start,
    })
}

pub(super) fn geometry(
    d: &str,
    size: Point2D,
    pattern: &StrokePattern,
    width: f32,
    align: SceneStrokeAlign,
    even_odd: bool,
) -> Option<Parts> {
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
    let normal_offset = match align {
        SceneStrokeAlign::Inside => radius,
        SceneStrokeAlign::Center => 0.0,
        SceneStrokeAlign::Outside => -radius,
    };
    let outside = align == SceneStrokeAlign::Outside;
    let dual_round = outside && pattern.cap == PathStrokeCap::Round;
    let mut glyphs = CapGlyphs::new();
    let mut turns = CapGlyphs::new();
    for contour in &contours {
        let Some(last) = contour.last() else { continue };
        let ranges = dash_ranges(pattern, last.end, budget)?;
        budget -= ranges.len();
        let wraps = ranges.first().is_some_and(|r| r[0] == 0.0)
            && ranges.last().is_some_and(|r| r[1] == last.end);
        for [begin, end] in ranges {
            for (distance, start) in [(begin, true), (end, false)] {
                let seam =
                    wraps && ((start && distance == 0.0) || (!start && distance == last.end));
                if seam && !dual_round {
                    continue;
                }
                if let Some(tip) =
                    endpoint(&contours, contour, distance, start, even_odd, normal_offset)
                {
                    if outside
                        && pattern.cap == PathStrokeCap::Square
                        && turns.append_square_turn(contour, &tip, radius, end - begin)
                    {
                        continue;
                    }
                    let tangent = contour[tip.edge].tangent;
                    let toward_gap = if start { -tangent } else { tangent };
                    if !seam {
                        glyphs.append(tip.shifted, toward_gap, radius, pattern.cap);
                    }
                    if dual_round {
                        // The inward partner is normally clipped away. At a
                        // different edge, including the close seam, it can
                        // contribute to the exterior silhouette.
                        glyphs.append(2.0 * tip.at - tip.shifted, tangent, radius, pattern.cap);
                    }
                }
            }
        }
    }
    Some(Parts {
        glyphs: glyphs.finish(),
        turns: turns.finish(),
    })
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

    fn point(&mut self, command: char, p: DVec2) {
        let _ = write!(self.d, "{command}{:.6} {:.6}", p.x, p.y);
        self.include(p);
    }

    fn append_square_turn(
        &mut self,
        contour: &[Edge],
        tip: &DashTip,
        radius: f64,
        dash_span: f64,
    ) -> bool {
        let edge = &contour[tip.edge];
        let length = edge.end - edge.start;
        let (distance, vertex, stride, direction) = if tip.start {
            (tip.offset, edge.from, contour.len() - 1, -1.0)
        } else {
            (length - tip.offset, edge.to, 1, 1.0)
        };
        let mut remaining = radius - distance;
        if remaining <= 1e-9 || radius >= contour.last().unwrap().end {
            return false;
        }
        // At an endpoint exactly on a vertex, keep enough of the painted
        // side to give the backend the incoming tangent for its join.
        let first = if distance <= 1e-9 {
            let lead = length.min(dash_span).min(radius);
            if lead <= 1e-9 {
                return false;
            }
            vertex - edge.tangent * (direction * lead)
        } else {
            tip.at
        };
        self.point('M', first);
        self.point('L', vertex);
        let mut index = tip.edge;
        for _ in 0..contour.len() {
            index = (index + stride) % contour.len();
            let next = &contour[index];
            let segment = remaining.min(next.end - next.start);
            let start = if tip.start { next.to } else { next.from };
            self.point('L', start + next.tangent * (direction * segment));
            remaining -= segment;
            if remaining <= 1e-9 {
                break;
            }
        }
        true
    }

    fn append(&mut self, p: DVec2, toward_gap: DVec2, r: f64, cap: PathStrokeCap) {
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
            let t = toward_gap * r;
            let n = DVec2::new(-t.y, t.x);
            // Only extend into the gap. The other half is the authored
            // stem, and must not cover its nearby round or bevel join.
            for (i, p) in [p - n, p + t - n, p + t + n, p + n].into_iter().enumerate() {
                self.point(if i == 0 { 'M' } else { 'L' }, p);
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
