//! The authored box-space ramp and its projection into a paint rectangle.

use jian_ops_schema::style::LinearBoxGeometry;
use jian_widgets::Rect;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearBoxGradient {
    /// Canonical angle in degrees, 0° up and 90° right.
    pub angle_deg: f64,
    pub geometry: LinearBoxGeometry,
}

impl LinearBoxGradient {
    fn axis(self) -> Option<[f64; 2]> {
        let LinearBoxGeometry { center, length } = self.geometry;
        if !self.angle_deg.is_finite()
            || !center.into_iter().all(f64::is_finite)
            || !length.is_finite()
            || length <= 0.0
        {
            return None;
        }
        let (sin, cos) = self.angle_deg.rem_euclid(360.0).to_radians().sin_cos();
        Some([sin, -cos])
    }

    /// The grip positions in normalized box coordinates, without clamping.
    pub fn box_endpoints(self) -> Option<[[f64; 2]; 2]> {
        let axis = self.axis()?;
        let center = self.geometry.center;
        let half = self.geometry.length * 0.5;
        let [start, end] = [
            std::array::from_fn(|i| center[i] - half * axis[i]),
            std::array::from_fn(|i| center[i] + half * axis[i]),
        ];
        start
            .into_iter()
            .chain(end)
            .all(f64::is_finite)
            .then_some([start, end])
    }

    /// The two points for an ordinary document-space shader, not the grip
    /// positions. Inverse scale transports the box-space projection axis
    /// as a covector. Copying the grips directly skews non-square ramps.
    pub fn shader_endpoints(self, rect: Rect) -> Option<[[f64; 2]; 2]> {
        let size = [f64::from(rect.size.x), f64::from(rect.size.y)];
        let origin = [f64::from(rect.origin.x), f64::from(rect.origin.y)];
        if size.into_iter().any(|v| !v.is_finite() || v <= 0.0) {
            return None;
        }
        let axis = self.axis()?;
        let q = [axis[0] / size[0], axis[1] / size[1]];
        let q_sq = q[0] * q[0] + q[1] * q[1];
        let length = self.geometry.length;
        let a: [f64; 2] = std::array::from_fn(|i| {
            origin[i] + size[i] * (self.geometry.center[i] - 0.5 * length * axis[i])
        });
        let b = std::array::from_fn(|i| a[i] + length * (q[i] / q_sq));
        (a != b && a.into_iter().chain(b).all(f64::is_finite)).then_some([a, b])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_coefficients_match_box_space_on_the_measured_non_square_path() {
        let gradient = LinearBoxGradient {
            angle_deg: 118.61045966596521,
            geometry: LinearBoxGeometry {
                center: [0.375, -0.3409090909090909],
                length: 1.4238595552433715,
            },
        };
        let [a, b] = gradient.box_endpoints().unwrap();
        let [s, e] = gradient
            .shader_endpoints(Rect::xywh(22.0, 98.0, 68.0, 22.0))
            .unwrap();
        let t = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)
        };
        for (x, y) in [(1.0, 9.0), (30.0, 17.0), (55.0, 6.0), (64.0, 20.0)] {
            let expected = t([x / 68.0, y / 22.0], a, b);
            let actual = t([22.0 + x, 98.0 + y], s, e);
            assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
        }
        assert!((a[0] * 68.0 + 17.0).abs() < 1e-12);
        assert!((a[1] * 22.0 + 15.0).abs() < 1e-12);
        assert!((b[0] * 68.0 - 68.0).abs() < 1e-12);
        assert!((b[1] * 22.0).abs() < 1e-12);
    }

    #[test]
    fn empty_ramp_or_bounds_have_no_shader_line() {
        let gradient = LinearBoxGradient {
            angle_deg: 90.0,
            geometry: LinearBoxGeometry {
                center: [0.5, 0.5],
                length: 0.0,
            },
        };
        assert!(gradient
            .shader_endpoints(Rect::xywh(0.0, 0.0, 68.0, 22.0))
            .is_none());
        let sized = LinearBoxGradient {
            geometry: LinearBoxGeometry {
                length: 1.0,
                ..gradient.geometry
            },
            ..gradient
        };
        assert!(sized
            .shader_endpoints(Rect::xywh(0.0, 0.0, 0.0, 22.0))
            .is_none());
    }
}
