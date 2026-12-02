use std::f64::consts::FRAC_PI_2;
use std::fmt::Write as _;

// The output stores one subpath per dash. Bound the explicit geometry for
// extremely large boxes or tiny authored intervals.
const MAX_DASHES: usize = 4096;

pub(crate) struct DashPath {
    pub(crate) d: String,
    pub(crate) bounds: [f32; 4],
}

impl DashPath {
    pub(super) fn fit(w: f32, h: f32, radius: f32, dash: f32, gap: f32) -> Option<Self> {
        if ![w, h, dash, gap]
            .into_iter()
            .all(|v| v.is_finite() && v > 0.0)
            || !radius.is_finite()
            || radius < 0.0
        {
            return None;
        }
        let [w, h, r, dash, gap] = [w, h, radius, dash, gap].map(f64::from);
        let r = r.min(w.min(h) / 2.0);
        let cycle = dash + gap;
        let fraction = dash / cycle;
        if fraction >= 1.0 {
            return None;
        }
        let contour = Contour::new(w, h, r);
        let sides: [Side; 4] = std::array::from_fn(|i| {
            Side::fit(contour.corners[i + 1] - contour.corners[i], cycle, fraction)
        });
        let mut count = 0usize;
        for side in &sides {
            if side.pitch <= 0.0 {
                return None;
            }
            count = count.checked_add(side.periods)?;
        }
        if count > MAX_DASHES {
            return None;
        }

        let mut path = Self {
            d: String::new(),
            bounds: [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ],
        };
        for (i, side) in sides.iter().enumerate() {
            let corner = contour.corners[i];
            let incoming = sides[(i + 3) % 4];
            // The corner is interior to one open subpath. With zero radius
            // the two legs meet at a true join, not two independently capped
            // bars. With a radius the corner stays on the original circle.
            contour.append_dash(
                &mut path,
                corner - incoming.half_ink,
                corner + side.half_ink,
            );
            for k in 1..side.periods {
                let center = corner + k as f64 * side.pitch;
                contour.append_dash(&mut path, center - side.half_ink, center + side.half_ink);
            }
        }
        let [l, t, r, b] = path.bounds;
        // Both painter backends stop fitting axes at this local precision.
        (r - l > 0.01 && b - t > 0.01).then_some(path)
    }

    fn include(&mut self, [x, y]: [f32; 2]) {
        let [l, t, r, b] = self.bounds;
        self.bounds = [l.min(x), t.min(y), r.max(x), b.max(y)];
    }
}

#[derive(Clone, Copy)]
struct Side {
    periods: usize,
    pitch: f64,
    half_ink: f64,
}

impl Side {
    fn fit(length: f64, cycle: f64, fraction: f64) -> Self {
        let periods = (length / cycle).round().max(1.0) as usize;
        let pitch = length / periods as f64;
        Self {
            periods,
            pitch,
            half_ink: pitch * fraction / 2.0,
        }
    }
}

struct Contour {
    sections: [Section; 8],
    offsets: [f64; 9],
    // Side boundaries bisect the corner arcs. The top-left boundary is
    // before the first straight by half a quarter arc.
    corners: [f64; 5],
}

impl Contour {
    fn new(w: f64, h: f64, r: f64) -> Self {
        let sections = [
            Section::line([r, 0.0], [w - r, 0.0]),
            Section::arc([w - r, 0.0], [w, r], [w - r, r], r, -FRAC_PI_2),
            Section::line([w, r], [w, h - r]),
            Section::arc([w, h - r], [w - r, h], [w - r, h - r], r, 0.0),
            Section::line([w - r, h], [r, h]),
            Section::arc([r, h], [0.0, h - r], [r, h - r], r, FRAC_PI_2),
            Section::line([0.0, h - r], [0.0, r]),
            Section::arc([0.0, r], [r, 0.0], [r, r], r, 2.0 * FRAC_PI_2),
        ];
        let mut offsets = [0.0; 9];
        for (i, section) in sections.iter().enumerate() {
            offsets[i + 1] = offsets[i] + section.length;
        }
        let half_arc = r * FRAC_PI_2 / 2.0;
        let corners = [
            -half_arc,
            offsets[1] + half_arc,
            offsets[3] + half_arc,
            offsets[5] + half_arc,
            offsets[7] + half_arc,
        ];
        Self {
            sections,
            offsets,
            corners,
        }
    }

    fn append_dash(&self, path: &mut DashPath, start: f64, end: f64) {
        let perimeter = self.offsets[8];
        let length = end - start;
        let start = start.rem_euclid(perimeter);
        let end = start + length;
        let mut started = false;
        for lap in [0.0, perimeter] {
            if lap >= end {
                break;
            }
            for (section, offset) in self.sections.iter().zip(self.offsets) {
                let offset = offset + lap;
                let from = (start - offset).max(0.0);
                let to = (end - offset).min(section.length);
                if to <= from {
                    continue;
                }
                let from = section.point(from);
                let to = section.point(to);
                if from == to {
                    continue;
                }
                if !started {
                    let [x, y] = from;
                    let _ = write!(path.d, "M{x} {y}");
                    path.include(from);
                    started = true;
                }
                let [x, y] = to;
                if let Some(arc) = section.arc {
                    let r = arc.radius as f32;
                    let _ = write!(path.d, "A{r} {r} 0 0 1 {x} {y}");
                } else {
                    let _ = write!(path.d, "L{x} {y}");
                }
                // Every section is monotone on both axes, including a whole
                // quarter arc, so its endpoints suffice for tight bounds.
                path.include(to);
            }
        }
    }
}

struct Section {
    start: [f64; 2],
    end: [f64; 2],
    length: f64,
    arc: Option<Arc>,
}

#[derive(Clone, Copy)]
struct Arc {
    center: [f64; 2],
    radius: f64,
    angle: f64,
}

impl Section {
    fn line(start: [f64; 2], end: [f64; 2]) -> Self {
        let length = (end[0] - start[0]).abs() + (end[1] - start[1]).abs();
        Self {
            start,
            end,
            length,
            arc: None,
        }
    }

    fn arc(start: [f64; 2], end: [f64; 2], center: [f64; 2], radius: f64, angle: f64) -> Self {
        Self {
            start,
            end,
            length: radius * FRAC_PI_2,
            arc: Some(Arc {
                center,
                radius,
                angle,
            }),
        }
    }

    fn point(&self, at: f64) -> [f32; 2] {
        let p = if at == 0.0 {
            self.start
        } else if at == self.length {
            self.end
        } else if let Some(arc) = self.arc {
            let (sin, cos) = (arc.angle + at / arc.radius).sin_cos();
            [
                arc.center[0] + cos * arc.radius,
                arc.center[1] + sin * arc.radius,
            ]
        } else {
            let t = at / self.length;
            std::array::from_fn(|i| self.start[i] + t * (self.end[i] - self.start[i]))
        };
        p.map(|v| v as f32)
    }
}
