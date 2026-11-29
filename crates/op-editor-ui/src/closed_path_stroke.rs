//! A closed stroke keeps its original dash measure when aligned to either
//! side. The stem is clipped to that side without doubling its end caps.

use crate::layout_scene::{NodeKind, SceneNode, SceneStroke, SceneStrokeAlign};
use crate::render_backend::{PathStrokeCap, PathStrokeJoin, PatternedPath, StrokePattern};
use crate::{ImageBlendMode, Point2D, Rect, RenderBackend};

mod caps;

fn is_uniform_path(node: &SceneNode, stroke: SceneStroke) -> bool {
    matches!(node.kind, NodeKind::Path)
        && stroke.width.is_finite()
        && stroke.width > 0.0
        && stroke.width < f32::MAX / 8.0
        && stroke
            .sides
            .is_none_or(|sides| sides.iter().all(|w| *w == stroke.width))
}

pub(crate) fn is_sided(node: &SceneNode, stroke: SceneStroke) -> bool {
    stroke.align != SceneStrokeAlign::Center && is_uniform_path(node, stroke)
}

pub(crate) fn uses_svg_outline(node: &SceneNode, stroke: SceneStroke) -> bool {
    is_uniform_path(node, stroke)
        && (stroke.align != SceneStrokeAlign::Center
            || node
                .stroke_pattern
                .as_ref()
                .is_some_and(|p| p.cap == PathStrokeCap::Round && !p.intervals().is_empty()))
}

pub(crate) struct AlignedPathStroke {
    pub align: SceneStrokeAlign,
    pub stem: StrokePattern,
    pub parts: caps::Parts,
    pub width: f32,
}

pub(crate) struct Caps {
    pub d: String,
    pub bounds: Rect,
}

impl Caps {
    fn at(&self, rect: Rect, zoom: f32) -> Rect {
        Rect {
            origin: rect.origin + self.bounds.origin * zoom,
            size: self.bounds.size * zoom,
        }
    }
}

impl AlignedPathStroke {
    pub fn new(node: &SceneNode, stroke: SceneStroke, d: &str, size: Point2D) -> Option<Self> {
        if !is_sided(node, stroke) {
            return None;
        }
        Self::prepare(node, stroke, d, size)
    }

    pub fn for_svg(node: &SceneNode, stroke: SceneStroke, d: &str, size: Point2D) -> Option<Self> {
        if !uses_svg_outline(node, stroke) {
            return None;
        }
        Self::prepare(node, stroke, d, size)
    }

    fn prepare(node: &SceneNode, stroke: SceneStroke, d: &str, size: Point2D) -> Option<Self> {
        if !size.is_finite()
            || size.min_element() <= 0.0001
            || !op_editor_core::svg_path_has_closed_contours(d)
        {
            return None;
        }
        let fallback = StrokePattern::solid(PathStrokeCap::Butt, PathStrokeJoin::Round);
        let pattern = node.stroke_pattern.as_ref().unwrap_or(&fallback);
        let parts = if pattern.cap != PathStrokeCap::Butt && !pattern.intervals().is_empty() {
            caps::geometry(
                d,
                size,
                pattern,
                stroke.width,
                stroke.align,
                node.even_odd_fill,
            )?
        } else {
            caps::Parts::default()
        };
        let mut stem = pattern.clone();
        stem.cap = PathStrokeCap::Butt;
        Some(Self {
            align: stroke.align,
            stem,
            parts,
            width: stroke.width,
        })
    }

    pub fn stem_width(&self) -> f32 {
        if self.align == SceneStrokeAlign::Center {
            self.width
        } else {
            2.0 * self.width
        }
    }

    pub fn turn_pattern(&self) -> StrokePattern {
        StrokePattern::solid(PathStrokeCap::Butt, self.stem.join)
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
        let composite =
            (self.parts.glyphs.is_some() || self.parts.turns.is_some()) && color.a < 1.0;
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
        let clipped = backend.try_clip_svg_path_in_rect(
            d,
            rect,
            node.even_odd_fill,
            self.align == SceneStrokeAlign::Outside,
        );
        if clipped {
            let width = self.stem_width() * zoom;
            backend.stroke_patterned_path(PatternedPath {
                d,
                rect,
                color,
                width,
                scale: zoom,
                pattern: &self.stem,
            });
            if let Some(turns) = &self.parts.turns {
                backend.stroke_patterned_path(PatternedPath {
                    d: &turns.d,
                    rect: turns.at(rect, zoom),
                    color,
                    width,
                    scale: zoom,
                    pattern: &self.turn_pattern(),
                });
            }
            if let Some(caps) = &self.parts.glyphs {
                backend.fill_svg_path_in_rect_with_fill_rule(
                    &caps.d,
                    caps.at(rect, zoom),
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
