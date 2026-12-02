//! Rectangle emission helpers for the SVG serializer.

use super::{
    append_stroke_pattern, color_to_rgb, fill_attrs, fill_stroke_attrs, node_stroke_attrs,
    normalize_rect, stroke_attrs, xml_escape, CanvasStrokeGeometry,
};
use crate::layout_scene::{NodeKind, SceneNode};
use crate::rect_dash_fit::FittedRectStroke;
use crate::{Color, Point2D};
use std::fmt::Write as _;

impl FittedRectStroke {
    /// Emit the opted-in stroke as a vector overlay. The caller emits the
    /// editable shape's fill and children in their existing paint order.
    pub fn append_svg_stroke(&self, out: &mut String, origin: Point2D, color: Color) {
        let mut attrs = stroke_attrs(color, self.width);
        append_stroke_pattern(&mut attrs, &self.pattern, 1.0);
        let _ = write!(
            out,
            r#"<path d="{}" transform="translate({} {})" fill="none"{attrs}/>"#,
            self.path.d, origin.x, origin.y,
        );
    }
}

pub(super) fn emit_rect(out: &mut String, node: &SceneNode) {
    if node.fill.is_none()
        && node.gradient.is_none()
        && node.stroke.is_none()
        && !matches!(node.kind, NodeKind::Rect)
    {
        return;
    }
    if let Some((fit, color)) = fitted_stroke(node) {
        emit_rect_fill(out, node);
        fit.append_svg_stroke(out, node.bounds.origin, color);
        return;
    }
    emit_rect_shape(out, node, Some(&node.id), &fill_stroke_attrs(node));
}

pub(super) fn emit_rect_fill(out: &mut String, node: &SceneNode) {
    emit_rect_shape(out, node, Some(&node.id), &fill_attrs(node));
}

pub(super) fn emit_rect_with_join(
    out: &mut String,
    node: &SceneNode,
    paths: &CanvasStrokeGeometry,
) -> bool {
    let Some((path, bounds)) = paths.placed_outline(node, node.bounds, 1.0) else {
        return false;
    };
    let Some(stroke) = node.stroke else {
        return false;
    };
    emit_rect_fill(out, node);
    let _ = write!(
        out,
        r#"<path d="{path}" transform="translate({} {})" fill="{}" fill-opacity="{}" fill-rule="evenodd"/>"#,
        bounds.origin.x,
        bounds.origin.y,
        color_to_rgb(stroke.color),
        stroke.color.a,
    );
    true
}

pub(super) fn emit_widget_frame_background(out: &mut String, node: &SceneNode, defer_stroke: bool) {
    let attrs = if defer_stroke {
        fill_attrs(node)
    } else {
        fill_stroke_attrs(node)
    };
    // The widget group owns the scene id; this background is a paint detail.
    emit_rect_shape(out, node, None, &attrs);
}

pub(super) fn emit_rect_stroke_overlay(out: &mut String, node: &SceneNode) {
    if node.stroke.is_none() {
        return;
    }
    if let Some((fit, color)) = fitted_stroke(node) {
        fit.append_svg_stroke(out, node.bounds.origin, color);
        return;
    }
    let attrs = format!(r#" fill="none"{}"#, node_stroke_attrs(node));
    // The overlay is a paint detail, not a second scene node. Leaving it
    // unlabelled avoids collisions with authored ids such as `foo-stroke`.
    emit_rect_shape(out, node, None, &attrs);
}

fn fitted_stroke(node: &SceneNode) -> Option<(FittedRectStroke, Color)> {
    let color = node.stroke?.color;
    Some((FittedRectStroke::for_opted_in_box(node)?, color))
}

fn emit_rect_shape(out: &mut String, node: &SceneNode, id: Option<&str>, attrs: &str) {
    let rect = normalize_rect(node.bounds);
    if rect.size.x == 0.0 && rect.size.y == 0.0 {
        return;
    }
    let rx = if node.corner_radius > 0.0 {
        format!(r#" rx="{}""#, node.corner_radius)
    } else {
        String::new()
    };
    let id = id
        .map(|id| format!(r#" id="{}""#, xml_escape(id)))
        .unwrap_or_default();
    let _ = write!(
        out,
        r#"<rect{id} x="{}" y="{}" width="{}" height="{}"{rx}{attrs}/>"#,
        rect.origin.x, rect.origin.y, rect.size.x, rect.size.y,
    );
}
