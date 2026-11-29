//! Opaque geometry coverage, independent of paint alpha, images and effects.

use super::*;
use crate::layout_scene::{SceneFillLayer, SceneGradient, SceneStroke};
use crate::widgets::canvas_stroke_pattern as pattern;
use crate::widgets::canvas_viewport_overlay::paint_rect_stroke;
use crate::Color;

pub(super) fn paint_coverage(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    viewport_origin: Point2D,
    zoom: f32,
) {
    // Do not approximate a glyph, composite object, or unknown silhouette
    // with its bounds. Unsupported sources produce an empty mask run.
    if !node.children.is_empty()
        || node.widget.is_some()
        || node.opacity <= 0.0
        || node.composite_opacity <= 0.0
    {
        return;
    }

    let rect = node_world_rect(node, viewport_origin, zoom);
    let fill = has_vector_fill(node).then_some(Color::WHITE);
    let stroke = node.stroke.and_then(opaque_stroke);

    match node.kind {
        NodeKind::Frame | NodeKind::Rect => {
            if let Some(fill) = fill {
                let radius = node.corner_radius * zoom;
                if let Some(radii) = scaled_non_uniform_corner_radii(node, zoom) {
                    cx.backend.fill_round_rect_per_corner(rect, radii, fill);
                } else if radius > 0.5 {
                    cx.backend.fill_round_rect(rect, radius, fill);
                } else {
                    cx.backend.fill_rect(rect, fill);
                }
            }
            if let Some(stroke) = stroke {
                paint_rect_stroke(cx, node, rect, zoom, stroke);
            }
        }
        NodeKind::Ellipse => {
            shapes::paint_ellipse_shape(cx, node, rect, zoom, Some((fill, stroke)), None)
        }
        NodeKind::Polygon => {
            let points = regular_polygon_points(rect, node.polygon_sides);
            if let Some(fill) = fill {
                cx.backend.fill_polygon(&points, fill);
            }
            if let Some(stroke) =
                stroke.filter(|s| !pattern::paint_polyline(cx, node, &points, true, zoom, *s))
            {
                cx.backend
                    .stroke_polygon(&points, stroke.color, stroke.width * zoom);
            }
        }
        NodeKind::Path => {
            if let Some(path) = node.svg_path.as_deref() {
                if let Some(fill) = fill {
                    cx.backend.fill_svg_path_in_rect_with_fill_rule(
                        path,
                        rect,
                        fill,
                        node.even_odd_fill,
                    );
                }
                if let Some(stroke) =
                    stroke.filter(|s| !pattern::paint_path(cx, node, path, rect, zoom, *s))
                {
                    cx.backend.stroke_svg_path_in_rect(
                        path,
                        rect,
                        stroke.color,
                        stroke.width * zoom,
                    );
                }
            } else {
                let points = flatten_path_points(node);
                let world = world_path_points(points.as_slice(), viewport_origin, zoom);
                if let Some(fill) = fill.filter(|_| node.path_closed) {
                    cx.backend.fill_polygon(world.as_slice(), fill);
                }
                if let Some(stroke) = stroke.filter(|s| {
                    !pattern::paint_polyline(cx, node, world.as_slice(), node.path_closed, zoom, *s)
                }) {
                    for pair in world.as_slice().windows(2) {
                        cx.backend
                            .stroke_line(pair[0], pair[1], stroke.color, stroke.width * zoom);
                    }
                }
            }
        }
        NodeKind::Line => {
            let endpoints = [rect.origin, rect.origin + rect.size];
            if let Some(stroke) =
                stroke.filter(|s| !pattern::paint_polyline(cx, node, &endpoints, false, zoom, *s))
            {
                cx.backend.stroke_line(
                    rect.origin,
                    rect.origin + rect.size,
                    stroke.color,
                    stroke.width * zoom,
                );
            }
        }
        NodeKind::Group | NodeKind::Text | NodeKind::Other(_) => {}
    }
}

fn opaque_stroke(mut stroke: SceneStroke) -> Option<SceneStroke> {
    if stroke.color.a <= 0.0
        || !(stroke.width > 0.0
            || stroke
                .sides
                .is_some_and(|sides| sides.iter().any(|w| *w > 0.0)))
    {
        return None;
    }
    stroke.color = Color::WHITE;
    Some(stroke)
}

fn has_vector_fill(node: &SceneNode) -> bool {
    if !node.fill_layers.is_empty() {
        return node.fill_layers.iter().any(|layer| match layer {
            SceneFillLayer::Solid { color, .. } => color.a > 0.0,
            SceneFillLayer::Gradient { gradient, .. } => visible_gradient(gradient),
            SceneFillLayer::Shader { shader, .. } => shader.opacity > 0.0,
            SceneFillLayer::Image { opacity, .. } => *opacity > 0.0,
        });
    }
    if node.image_src.is_some() {
        return true;
    }
    if let Some(shader) = &node.shader {
        return shader.opacity > 0.0;
    }
    if let Some(gradient) = &node.gradient {
        return visible_gradient(gradient);
    }
    node.fill.is_some_and(|fill| fill.a > 0.0)
}

fn visible_gradient(gradient: &SceneGradient) -> bool {
    match gradient {
        SceneGradient::Linear { opacity, stops, .. }
        | SceneGradient::BoxLinear { opacity, stops, .. }
        | SceneGradient::BoxRadial { opacity, stops, .. }
        | SceneGradient::Radial { opacity, stops, .. } => {
            *opacity > 0.0 && stops.iter().any(|stop| stop.color.a > 0.0)
        }
        SceneGradient::Mesh {
            opacity, colors, ..
        } => *opacity > 0.0 && colors.iter().any(|color| color.a > 0.0),
    }
}
