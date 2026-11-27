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
        if !matches!(node.kind, NodeKind::Rect)
            || !node.children.is_empty()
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
            return Err("Layer Blur outside a solid, unstroked rectangle leaf");
        }

        // Pen's 6, 15.5, and rotated 12 probes use sigma=radius/2 and a
        // user-space region outsetting the pre-transform silhouette by 3σ.
        // This serializer's rects already use absolute layout coordinates.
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
