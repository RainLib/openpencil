//! Geometry-only producer plan for a Pen shader fill. No layer snapshot,
//! viewport transform, cull, authored ink, child, or composition opacity
//! enters this plan. The existing fill stack still owns output compositing.

use super::canvas_text_edit::TextEditLayout;
use super::canvas_viewport_overlay::scaled_non_uniform_corner_radii;
use super::canvas_viewport_paint::{arc_polygon, is_full_oval};
use super::canvas_viewport_text::paint_sdf_glyph_coverage;
use crate::layout_scene::{regular_polygon_points, NodeKind, SceneNode};
use crate::pen_sdf::{
    AnalyticField, FieldBinding, FragmentDomain, Geometry, LocalRect, ScaleTranslate,
};
use crate::{Color, Point2D, Rect, RenderBackend};
use jian_scene::path_geometry::flatten_path_points;
use std::{borrow::Cow, fmt::Write as _};

/// An intrinsic clip on node-local coverage, using the backend's exact geometry.
pub type LocalFillClip<'a> = dyn Fn(&mut dyn RenderBackend) + 'a;

/// A full node-local field and its exact vector (or glyph) coverage recipe.
/// The producer can materialize `analytic()` or replay opaque AA geometry on
/// a separate compatible surface. The plan borrows the node and text layout
/// only until that synchronous replay finishes.
pub struct FillSdfPlan<'a> {
    domain: FragmentDomain,
    binding: FieldBinding,
    local_rect: Rect,
    coverage_map: ScaleTranslate,
    shape: FillShape<'a>,
    clip: Option<&'a LocalFillClip<'a>>,
}

enum FillShape<'a> {
    Rect,
    RoundRect(f32),
    PerCorner([f32; 4]),
    Oval,
    Polygon(Vec<Point2D>),
    SvgPath {
        path: Cow<'a, str>,
        fit: Rect,
        even_odd: bool,
    },
    Glyphs {
        node: &'a SceneNode,
        layout: &'a TextEditLayout,
    },
}

impl<'a> FillSdfPlan<'a> {
    /// Use resolved document dimensions and the camera DPR. The node's
    /// own child clip does not clip its fill. Widget chrome and stroke-only
    /// shapes do not masquerade as rectangular fill geometry.
    pub fn for_vector(node: &'a SceneNode, camera_dpr: f32) -> Option<Self> {
        if node.widget.is_some() {
            return None;
        }
        Self::new(node.bounds.size, camera_dpr, |rect| match node.kind {
            NodeKind::Rect | NodeKind::Frame => box_shape(node),
            NodeKind::Ellipse => ellipse_shape(node, rect),
            NodeKind::Polygon => polygon(regular_polygon_points(rect, node.polygon_sides)),
            NodeKind::Path => path_shape(node, rect),
            NodeKind::Group | NodeKind::Line | NodeKind::Text | NodeKind::Other(_) => None,
        })
    }

    /// Use the same doc-space layout as the receiving text fill, including
    /// the current draft if it is being painted. Do not use the text box or
    /// inherit its per-run ink as a substitute for glyph coverage.
    pub fn for_text(
        node: &'a SceneNode,
        layout: &'a TextEditLayout,
        camera_dpr: f32,
    ) -> Option<Self> {
        if node.kind != NodeKind::Text || node.widget.is_some() || node.text.as_deref()?.is_empty()
        {
            return None;
        }
        Self::new(node.bounds.size, camera_dpr, |_| {
            Some(FillShape::Glyphs { node, layout })
        })
    }

    fn new(
        size: Point2D,
        camera_dpr: f32,
        describe: impl FnOnce(Rect) -> Option<FillShape<'a>>,
    ) -> Option<Self> {
        let size = [size.x, size.y];
        let crop = LocalRect {
            origin: [0.0; 2],
            size,
        };
        let domain = FragmentDomain::new(size, crop)?;
        let binding = domain.geometry_field(camera_dpr)?;
        let pixels = binding.tile().pixels();
        let scale = std::array::from_fn(|axis| pixels[axis] as f32 / size[axis]);
        if !scale.into_iter().all(|s| s.is_finite() && s > 0.0) {
            return None;
        }
        let local_rect = Rect::xywh(0.0, 0.0, size[0], size[1]);
        Some(Self {
            domain,
            binding,
            local_rect,
            coverage_map: ScaleTranslate {
                scale,
                translate: [0.0; 2],
            },
            shape: describe(local_rect)?,
            clip: None,
        })
    }

    /// Supply an additional intrinsic clip owned by this fill, not the
    /// destination/ancestor clip. The callback only clips, in node-local
    /// coordinates, and disables the analytic route.
    pub fn with_local_clip(mut self, clip: &'a LocalFillClip<'a>) -> Self {
        self.clip = Some(clip);
        self
    }

    pub fn domain(&self) -> FragmentDomain {
        self.domain
    }

    pub fn binding(&self) -> FieldBinding {
        self.binding
    }

    /// Node-local coordinates to an identity AA target of `tile().pixels()`.
    /// Use the exact per-axis realized scale. The alpha kernel still uses the
    /// tile's capped uniform density for its signed-distance gain.
    pub fn coverage_to_pixels(&self) -> ScaleTranslate {
        self.coverage_map
    }

    /// Path, local fit rect and even-odd flag, also suitable for the
    /// receiving fill's exact clip. A lowered editable contour may only
    /// occupy part of the node's logical box.
    pub fn fitted_svg(&self) -> Option<(&str, Rect, bool)> {
        let FillShape::SvgPath {
            path,
            fit,
            even_odd,
        } = &self.shape
        else {
            return None;
        };
        Some((path.as_ref(), *fit, *even_odd))
    }

    /// Match the generated draw to the same intrinsic outline used by the
    /// field. The caller scopes the clip and does not also apply the legacy
    /// node outline. Text keeps the receiving stack's single glyph mask.
    pub(super) fn clip_output(&self, painter: &mut dyn RenderBackend, bounds: Rect, zoom: f32) {
        match &self.shape {
            FillShape::Rect => painter.clip_rect(bounds),
            FillShape::RoundRect(radius) => painter.clip_round_rect(bounds, radius * zoom),
            FillShape::PerCorner(radii) => {
                painter.clip_round_rect_per_corner(bounds, radii.map(|r| r * zoom));
            }
            FillShape::Oval => painter.clip_oval(bounds),
            FillShape::Polygon(points) => {
                let placed: Vec<_> = points.iter().map(|&p| bounds.origin + p * zoom).collect();
                painter.clip_polygon(&placed);
            }
            FillShape::SvgPath {
                path,
                fit,
                even_odd,
            } => {
                let fit = if *fit == self.local_rect {
                    bounds
                } else {
                    Rect {
                        origin: bounds.origin + fit.origin * zoom,
                        size: fit.size * zoom,
                    }
                };
                painter.clip_svg_path_in_rect(path, fit, *even_odd);
            }
            FillShape::Glyphs { .. } => {}
        }
        if let Some(clip) = self.clip {
            painter.translate(bounds.origin);
            painter.scale(Point2D::splat(zoom), Point2D::ZERO);
            clip(painter);
            painter.scale(Point2D::splat(zoom.recip()), Point2D::ZERO);
            painter.translate(-bounds.origin);
        }
    }

    /// Both the source geometry for Native and its validated uniforms for
    /// CanvasKit. If ineligible, replay `paint_coverage` into the field tile.
    pub fn analytic(&self) -> Option<(Geometry, AnalyticField)> {
        if self.clip.is_some() {
            return None;
        }
        let bounds = self.domain.output();
        let geometry = match &self.shape {
            FillShape::Rect => Geometry::Rect(bounds),
            FillShape::RoundRect(radius) => Geometry::RoundRect {
                bounds,
                radius: *radius,
            },
            FillShape::Oval => Geometry::Oval(bounds),
            _ => return None,
        };
        Some((geometry, geometry.prepare(self.binding.tile())?))
    }

    /// Draw one opaque shape into a transparent detached target with the
    /// `coverage_to_pixels` matrix already installed. The producer must
    /// use the real Skia/CanvasKit AA shape and path methods, not the basic
    /// `Painter` trait approximations. Sample only the output alpha.
    pub fn paint_coverage(&self, painter: &mut dyn RenderBackend) {
        if let Some(clip) = self.clip {
            painter.save();
            clip(painter);
        }
        // Emit the vector edge once. Clipping to the same silhouette and
        // drawing the edge again would square fractional edge coverage.
        let rect = self.local_rect;
        match &self.shape {
            FillShape::Rect => painter.fill_rect(rect, Color::WHITE),
            FillShape::RoundRect(radius) => painter.fill_round_rect(rect, *radius, Color::WHITE),
            FillShape::PerCorner(radii) => {
                painter.fill_round_rect_per_corner(rect, *radii, Color::WHITE)
            }
            FillShape::Oval => painter.fill_oval(rect, Color::WHITE),
            FillShape::Polygon(points) => painter.fill_polygon(points, Color::WHITE),
            FillShape::SvgPath {
                path,
                fit,
                even_odd,
            } => {
                painter.fill_svg_path_in_rect_with_fill_rule(path, *fit, Color::WHITE, *even_odd);
            }
            FillShape::Glyphs { node, layout } => {
                paint_sdf_glyph_coverage(painter, node, layout, rect)
            }
        }
        if self.clip.is_some() {
            painter.restore();
        }
    }
}

fn box_shape(node: &SceneNode) -> Option<FillShape<'_>> {
    if !node.corner_radius.is_finite()
        || node
            .corner_radii
            .is_some_and(|radii| !radii.into_iter().all(f32::is_finite))
    {
        return None;
    }
    if let Some(radii) = scaled_non_uniform_corner_radii(node, 1.0) {
        Some(FillShape::PerCorner(radii.map(|r| r.max(0.0))))
    } else if node.corner_radius > 0.0 {
        // Do not apply the destination painter's zoom-based half-pixel LOD.
        Some(FillShape::RoundRect(node.corner_radius))
    } else {
        Some(FillShape::Rect)
    }
}

fn ellipse_shape(node: &SceneNode, rect: Rect) -> Option<FillShape<'_>> {
    let start = node.arc_start_angle.unwrap_or(0.0);
    let sweep = node.arc_sweep_angle.unwrap_or(360.0);
    let inner = node.arc_inner_radius.unwrap_or(0.0);
    if ![start, sweep, inner].into_iter().all(f32::is_finite) {
        return None;
    }
    if is_full_oval(node) {
        return Some(FillShape::Oval);
    }
    polygon(arc_polygon(rect, start, sweep, inner.clamp(0.0, 1.0)))
}

fn polygon<'a>(points: Vec<Point2D>) -> Option<FillShape<'a>> {
    (points.len() >= 3 && points.iter().all(|point| point.is_finite()))
        .then_some(FillShape::Polygon(points))
}

fn path_shape(node: &SceneNode, fit: Rect) -> Option<FillShape<'_>> {
    if let Some(path) = node.svg_path.as_deref() {
        return (!path.trim().is_empty()).then_some(FillShape::SvgPath {
            path: Cow::Borrowed(path),
            fit,
            even_odd: node.even_odd_fill,
        });
    }
    if !node.path_closed {
        return None;
    }
    let points = flatten_path_points(node);
    let local: Vec<_> = points
        .as_slice()
        .iter()
        .map(|&p| p - node.bounds.origin)
        .collect();
    if node.even_odd_fill {
        return even_odd_outline(&local);
    }
    polygon(local)
}

/// The polygon primitive uses winding only. Reuse the exact path painter
/// for an even-odd editable outline, with a no-op fit to its own bounds.
fn even_odd_outline<'a>(points: &[Point2D]) -> Option<FillShape<'a>> {
    let [first, _, _, ..] = points else {
        return None;
    };
    if !points.iter().all(|point| point.is_finite()) {
        return None;
    }
    let (min, max) = points
        .iter()
        .copied()
        .fold((*first, *first), |(min, max), p| (min.min(p), max.max(p)));
    let size = max - min;
    if !size.is_finite() || size.min_element() <= 0.0 {
        return None;
    }
    let mut svg = String::new();
    for (i, p) in points.iter().enumerate() {
        let verb = if i == 0 { 'M' } else { 'L' };
        let local = *p - min;
        write!(svg, "{verb}{} {} ", local.x, local.y).ok()?;
    }
    svg.push('Z');
    Some(FillShape::SvgPath {
        path: Cow::Owned(svg),
        fit: Rect { origin: min, size },
        even_odd: true,
    })
}

#[cfg(test)]
mod tests;
