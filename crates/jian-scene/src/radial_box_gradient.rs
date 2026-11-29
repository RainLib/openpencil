//! Project an editable box-space unit circle into document or paint space.

use jian_ops_schema::style::RadialBoxGeometry;
use jian_widgets::Rect;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialBoxGradient(pub RadialBoxGeometry);

impl RadialBoxGradient {
    /// Affine coefficients in SVG order `[a, b, c, d, e, f]` so a point in
    /// the canonical unit circle projects to `(ax + cy + e, bx + dy + f)`.
    pub fn shader_matrix(self, rect: Rect) -> Option<[f64; 6]> {
        let RadialBoxGeometry {
            center: [cx, cy],
            axes: [[ax, ay], [bx, by]],
        } = self.0;
        let [w, h] = [f64::from(rect.size.x), f64::from(rect.size.y)];
        let [x, y] = [f64::from(rect.origin.x), f64::from(rect.origin.y)];
        let matrix = [w * ax, h * ay, w * bx, h * by, x + w * cx, y + h * cy];
        let [a, b, c, d, ..] = matrix;
        let determinant = a * d - b * c;
        (w > 0.0
            && h > 0.0
            && determinant.is_finite()
            && determinant != 0.0
            && matrix.into_iter().all(f64::is_finite))
        .then_some(matrix)
    }
}
