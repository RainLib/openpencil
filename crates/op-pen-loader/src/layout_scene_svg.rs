//! Supply SVG hit geometry to the same layout scene on native and web.

use jian_scene::layout_scene_hit::SvgHitContour;
use op_editor_core::render_backend::Point2D;
use std::sync::Arc;

pub(super) fn hit_contours(d: &str) -> Option<Arc<[SvgHitContour]>> {
    let outline = op_editor_core::svg_path_outline(d)?;
    let [x, y, w, h] = outline.bounds;
    let sx = if w > 0.0 { 1.0 / w } else { 0.0 };
    let sy = if h > 0.0 { 1.0 / h } else { 0.0 };
    Some(
        outline
            .contours
            .into_iter()
            .map(|(points, closed)| SvgHitContour {
                points: points
                    .into_iter()
                    .map(|p| Point2D::new(((p.x - x) * sx) as f32, ((p.y - y) * sy) as f32))
                    .collect(),
                closed,
            })
            .collect(),
    )
}
