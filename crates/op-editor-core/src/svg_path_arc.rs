//! SVG elliptical-arc endpoint-to-centre conversion. Shared by exact bounds
//! and the interactive outline so a visible arc and its hit area agree.

use glam::DVec2;

pub(super) struct Arc {
    centre: DVec2,
    u: DVec2,
    v: DVec2,
    start: f64,
    sweep: f64,
}

impl Arc {
    #[cfg_attr(target_arch = "wasm32", inline(never))]
    pub(super) fn new(
        a: DVec2,
        b: DVec2,
        radii: DVec2,
        degrees: f64,
        large: bool,
        forward: bool,
    ) -> Option<Self> {
        let mut r = radii.abs();
        if a == b || r.min_element() <= 0.0 {
            return None;
        }
        let x_axis = DVec2::from_angle(degrees.to_radians());
        let y_axis = x_axis.perp();
        let half = (a - b) * 0.5;
        let p = DVec2::new(half.dot(x_axis), half.dot(y_axis));
        let scale = (p / r).length().max(1.0);
        r *= scale;
        let q = p / r;
        let q2 = q.length_squared();
        let sign = if large == forward { -1.0 } else { 1.0 };
        let c = DVec2::new(q.y, -q.x) * (((1.0 - q2) / q2).max(0.0).sqrt() * sign);
        let u = x_axis * r.x;
        let v = y_axis * r.y;
        let centre = (a + b) * 0.5 + u * c.x + v * c.y;
        let from = q - c;
        let to = -q - c;
        let start = from.y.atan2(from.x);
        let mut sweep = from.perp_dot(to).atan2(from.dot(to));
        if forward && sweep < 0.0 {
            sweep += std::f64::consts::TAU;
        }
        if !forward && sweep > 0.0 {
            sweep -= std::f64::consts::TAU;
        }
        (centre.is_finite() && u.is_finite() && v.is_finite() && sweep.is_finite()).then_some(
            Self {
                centre,
                u,
                v,
                start,
                sweep,
            },
        )
    }

    fn at(&self, angle: f64) -> DVec2 {
        let (sin, cos) = angle.sin_cos();
        self.centre + self.u * cos + self.v * sin
    }

    pub(super) fn extrema(&self, mut include: impl FnMut(f64, f64)) {
        use std::f64::consts::{PI, TAU};
        let x = self.v.x.atan2(self.u.x);
        let y = self.v.y.atan2(self.u.y);
        for angle in [x, x + PI, y, y + PI] {
            let travelled = ((angle - self.start) * self.sweep.signum()).rem_euclid(TAU);
            if travelled <= self.sweep.abs() {
                let p = self.at(angle);
                include(p.x, p.y);
            }
        }
    }

    pub(super) fn samples(&self, points: &mut Vec<DVec2>) {
        let steps = (self.sweep.abs() * 16.0).ceil().clamp(2.0, 96.0) as u32;
        for step in 1..steps {
            points.push(self.at(self.start + self.sweep * f64::from(step) / f64::from(steps)));
        }
    }
}
