//! Emit vector SVG paint-server definitions for scene gradients.

use super::color_to_rgb;
use crate::layout_scene::SceneGradient;
use crate::{Color, Rect};
use std::fmt::Write as _;

pub(super) fn emit_gradient(out: &mut String, id: &str, gradient: &SceneGradient, bounds: Rect) {
    match gradient {
        SceneGradient::Linear {
            angle_deg,
            opacity,
            stops,
        } => {
            let angle = (angle_deg - 90.0).to_radians();
            let cx = bounds.origin.x + bounds.size.x * 0.5;
            let cy = bounds.origin.y + bounds.size.y * 0.5;
            let dx = angle.cos() * bounds.size.x * 0.5;
            let dy = angle.sin() * bounds.size.y * 0.5;
            emit_linear_def(
                out,
                id,
                [[cx - dx, cy - dy], [cx + dx, cy + dy]],
                stops,
                *opacity,
            );
        }
        SceneGradient::BoxLinear {
            ramp,
            opacity,
            stops,
        } => {
            if let Some(line) = ramp.shader_endpoints(bounds) {
                emit_linear_def(out, id, line, stops, *opacity);
            } else if let Some(stop) = stops.first() {
                emit_solid_gradient(out, id, stop.color, *opacity);
            }
        }
        SceneGradient::Radial {
            cx,
            cy,
            radius,
            opacity,
            stops,
        } => {
            let center_x = bounds.origin.x + bounds.size.x * cx.clamp(0.0, 1.0);
            let center_y = bounds.origin.y + bounds.size.y * cy.clamp(0.0, 1.0);
            let outer = (bounds.size.x.max(bounds.size.y) * radius.clamp(0.0, 1.0)).max(0.01);
            let _ = write!(
                out,
                r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{center_x}" cy="{center_y}" r="{outer}">"#
            );
            emit_stops(out, stops, *opacity);
            out.push_str("</radialGradient>");
        }
        SceneGradient::BoxRadial {
            ramp,
            opacity,
            stops,
        } => {
            // Use normalized coordinates. For SVG paths the element's fit
            // transform would otherwise apply a second time to a field
            // emitted in the enclosing scene's user space.
            if let Some([a, b, c, d, e, f]) = ramp.shader_matrix(Rect::xywh(0.0, 0.0, 1.0, 1.0)) {
                let _ = write!(
                    out,
                    r#"<radialGradient id="{id}" gradientUnits="objectBoundingBox" cx="0" cy="0" r="1" gradientTransform="matrix({a} {b} {c} {d} {e} {f})">"#
                );
                emit_stops(out, stops, *opacity);
                out.push_str("</radialGradient>");
            } else if let Some(stop) = stops.first() {
                emit_solid_gradient(out, id, stop.color, *opacity);
            }
        }
        SceneGradient::Mesh {
            colors, opacity, ..
        } => {
            if let Some(color) = colors.first() {
                emit_solid_gradient(out, id, *color, *opacity);
            }
        }
    }
}

fn emit_linear_def<T: std::fmt::Display>(
    out: &mut String,
    id: &str,
    [[x1, y1], [x2, y2]]: [[T; 2]; 2],
    stops: &[crate::layout_scene::SceneGradientStop],
    opacity: f32,
) {
    let _ = write!(
        out,
        r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">"#
    );
    emit_stops(out, stops, opacity);
    out.push_str("</linearGradient>");
}

fn emit_solid_gradient(out: &mut String, id: &str, color: Color, opacity: f32) {
    let rgb = color_to_rgb(color);
    let alpha = color.a * opacity;
    let _ = write!(
        out,
        r#"<linearGradient id="{id}"><stop offset="0" stop-color="{rgb}" stop-opacity="{alpha}"/><stop offset="1" stop-color="{rgb}" stop-opacity="{alpha}"/></linearGradient>"#
    );
}

fn emit_stops(out: &mut String, stops: &[crate::layout_scene::SceneGradientStop], opacity: f32) {
    // `SceneGradient::opacity` already includes the node's cumulative
    // layer opacity, matching the canvas shader path. Applying
    // `SceneNode::opacity` again here or on an enclosing group would
    // double-dim gradients and descendants.
    for stop in stops {
        let _ = write!(
            out,
            r#"<stop offset="{}" stop-color="{}" stop-opacity="{}"/>"#,
            stop.offset.clamp(0.0, 1.0),
            color_to_rgb(stop.color),
            stop.color.a * opacity.clamp(0.0, 1.0)
        );
    }
}
