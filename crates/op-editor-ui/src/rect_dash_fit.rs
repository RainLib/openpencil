//! Vector stroke geometry for an explicitly side-fitted box.
//!
//! Ordinary SVG dashes have a continuous perimeter phase. Only a stroke
//! with the resolved typed policy can use this alternative.

mod geometry;
#[cfg(test)]
mod native_tests;
#[cfg(test)]
mod tests;

use self::geometry::DashPath;
use crate::layout_scene::{NodeKind, SceneNode, SceneStrokeAlign};
use crate::render_backend::{
    PathDashPlacement, PathStrokeCap, PathStrokeJoin, PatternedPath, StrokePattern,
};
use crate::{Color, Point2D, Rect, RenderBackend};

/// One open subpath per dash, in document units relative to the box origin.
/// Both painters and SVG use the same joined strokes, without a dash effect.
pub struct FittedRectStroke {
    pub(crate) path: DashPath,
    pub(crate) width: f32,
    pub(crate) pattern: StrokePattern,
}

impl FittedRectStroke {
    /// Prepare an opted-in rectangle or frame when its resolved style and
    /// geometry are in the supported slice.
    pub fn for_opted_in_box(node: &SceneNode) -> Option<Self> {
        let stroke = node.stroke?;
        let style = node.stroke_pattern.as_ref()?;
        if !matches!(style.placement(), PathDashPlacement::BoxSideFit) {
            return None;
        }
        let &[dash, gap] = style.intervals() else {
            return None;
        };
        if !matches!(node.kind, NodeKind::Rect | NodeKind::Frame)
            || node.widget.is_some()
            || node.image_src.is_some()
            || node.video.is_some()
            || stroke.align != SceneStrokeAlign::Center
            || stroke.sides.is_some()
            || !stroke.width.is_finite()
            || stroke.width <= 0.0
            || style.phase() != 0.0
            || style.cap != PathStrokeCap::Butt
            || style.join != PathStrokeJoin::Miter
            || node
                .corner_radii
                .is_some_and(|radii| radii != [node.corner_radius; 4])
        {
            return None;
        }
        let size = node.bounds.size;
        let path = DashPath::fit(size.x, size.y, node.corner_radius, dash, gap)?;
        Some(Self {
            path,
            width: stroke.width,
            pattern: StrokePattern::solid(style.cap, style.join),
        })
    }

    /// Draw through the shared Skia/CanvasKit path seam, retaining the original
    /// translation and scale even if no dash reaches a rounded box extremum.
    pub fn paint(
        &self,
        backend: &mut dyn RenderBackend,
        origin: Point2D,
        zoom: f32,
        color: Color,
    ) -> bool {
        let Some(req) = self.painter_path(origin, zoom, color) else {
            return false;
        };
        backend.stroke_patterned_path(req);
        true
    }

    fn painter_path(&self, origin: Point2D, zoom: f32, color: Color) -> Option<PatternedPath<'_>> {
        let [l, t, r, b] = self.path.bounds;
        let width = self.width * zoom;
        let rect = Rect {
            origin: origin + Point2D::new(l, t) * zoom,
            size: Point2D::new(r - l, b - t) * zoom,
        };
        if !width.is_finite()
            || width <= 0.0
            || !rect.origin.is_finite()
            || !rect.size.is_finite()
            || rect.size.min_element() < 0.0001
        {
            return None;
        }
        Some(PatternedPath {
            d: &self.path.d,
            rect,
            color,
            width,
            scale: zoom,
            pattern: &self.pattern,
        })
    }
}
