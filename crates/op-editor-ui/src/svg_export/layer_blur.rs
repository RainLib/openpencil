//! File SVG Gaussian filters for a bounded, ordinary vector subset.

use super::svg_id;
use crate::layout_scene::{Effect, NodeKind, SceneFillLayer, SceneFillType, SceneNode};
use crate::Rect;
use std::{collections::HashMap, fmt::Write as _};

pub(super) type LayerBlurs = HashMap<String, LayerBlur>;

pub(super) struct LayerBlur {
    pub(super) region: Rect,
    sigma: f32,
}

impl LayerBlur {
    pub(super) fn plan(node: &SceneNode) -> Result<Option<Self>, &'static str> {
        let mut radius = None;
        for effect in &node.effects {
            match effect {
                Effect::Blur(blur) if blur.radius == 0.0 => {}
                Effect::Blur(blur) if radius.is_none() && blur.radius > 0.0 => {
                    radius = Some(blur.radius);
                }
                _ => return Err("layer effects"),
            }
        }
        let Some(radius) = radius else {
            return Ok(None);
        };
        if !node.children.is_empty()
            || node.widget.is_some()
            || node.stroke.is_some()
            || node.image_src.is_some()
            || node.fill.is_none()
            || node.gradient.is_some()
            || node.fill_type != SceneFillType::Solid
            || !matches!(
                node.fill_layers.as_slice(),
                [] | [SceneFillLayer::Solid { .. }]
            )
        {
            return Err("Layer Blur outside a solid, unstroked vector leaf");
        }
        if !supported_outline(node) {
            return Err("this Layer Blur outline");
        }

        // Pen's 6, 15.5, and rotated 12 probes use sigma=radius/2 and a
        // user-space region outsetting the pre-transform silhouette by 3σ.
        // Its full ellipse and rotated polygon follow the same rule. The
        // shape's existing SVG paint already fits into the layout rect.
        let sigma = radius * 0.5;
        let halo = 3.0 * sigma;
        let r = node.bounds;
        let region = Rect::xywh(
            r.origin.x - halo,
            r.origin.y - halo,
            r.size.x + 2.0 * halo,
            r.size.y + 2.0 * halo,
        );
        if ![
            region.origin.x,
            region.origin.y,
            region.size.x,
            region.size.y,
        ]
        .into_iter()
        .all(f32::is_finite)
            || r.size.x <= 0.0
            || r.size.y <= 0.0
        {
            return Err("invalid Layer Blur geometry");
        }
        Ok(Some(Self { region, sigma }))
    }

    pub(super) fn emit_def(&self, out: &mut String, id: &str) {
        let r = self.region;
        let _ = write!(
            out,
            r#"<filter id="layer-blur-{id}" filterUnits="userSpaceOnUse" primitiveUnits="userSpaceOnUse" x="{}" y="{}" width="{}" height="{}" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="{}"/></filter>"#,
            r.origin.x, r.origin.y, r.size.x, r.size.y, self.sigma,
        );
    }

    pub(super) fn start_group(&self, out: &mut String, node: &SceneNode) {
        let _ = write!(
            out,
            r##"<g filter="url(#layer-blur-{})">"##,
            svg_id(&node.id)
        );
    }
}

fn supported_outline(node: &SceneNode) -> bool {
    match node.kind {
        NodeKind::Rect => true,
        // The existing ellipse emitter is a whole oval, not an arc or ring.
        NodeKind::Ellipse => {
            node.arc_start_angle.is_none_or(f32::is_finite)
                && node.arc_sweep_angle.is_none_or(|angle| angle == 360.0)
                && node.arc_inner_radius.is_none_or(|radius| radius == 0.0)
        }
        // Paint and SVG both use the preserved path when present. The legacy
        // anchors-only SVG emitter can straighten curves. Do not filter that
        // approximation or assume its paint occupies the layout rect.
        NodeKind::Path => node.svg_path.as_deref().is_some_and(closed_polygon),
        _ => false,
    }
}

fn closed_polygon(d: &str) -> bool {
    let d = d.trim();
    if !d.starts_with(['M', 'm']) || !d.ends_with(['Z', 'z']) {
        return false;
    }
    if !d[1..d.len() - 1].bytes().all(|b| {
        b.is_ascii_digit()
            || b.is_ascii_whitespace()
            || matches!(
                b,
                b'L' | b'l' | b'H' | b'h' | b'V' | b'v' | b',' | b'.' | b'+' | b'-' | b'e' | b'E'
            )
    }) {
        return false;
    }
    // The shared path fitter skips scaling either source dimension at or
    // below 0.01. Keep the validated range where the layout rect is the
    // fitted silhouette's bounds, including for nonuniform fits.
    op_editor_core::svg_path_data_bounds(d).is_some_and(|(x, y, width, height)| {
        [x, y, width, height].into_iter().all(f32::is_finite) && width > 0.01 && height > 0.01
    })
}
