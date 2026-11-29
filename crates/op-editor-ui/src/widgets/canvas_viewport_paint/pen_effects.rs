//! Pen's binding-relative shader selection and independent local visual crop.

use super::layer_bounds::pen_effects::{blur_sigmas, visual_bounds, PenBlurSigmas};
use crate::layout_scene::{SceneEffectStage, SceneNode, SceneShader};
use crate::pen_sdf::{ContentCapture, FragmentDomain, LocalRect};
use crate::{Point2D, Rect};

#[derive(Clone, Copy, Debug)]
pub enum PenEffectScale {
    /// Start at camera DPR and halve for zoomed-out editing and backdrop jobs.
    Canvas { zoom: f32, dpr: f32 },
    /// Raster/export callers request their explicit local render scale.
    Raster(f32),
}

impl PenEffectScale {
    fn density(self) -> Option<f32> {
        let density = match self {
            Self::Raster(density) => density,
            Self::Canvas { zoom, dpr } => {
                if !(zoom.is_finite() && zoom > 0.0 && dpr.is_finite() && dpr > 0.0) {
                    return None;
                }
                let threshold = 2.0 * f64::from(zoom) * f64::from(dpr);
                let mut density = f64::from(dpr);
                while density > threshold {
                    density *= 0.5;
                }
                density as f32
            }
        };
        (density.is_finite() && density > 0.0).then_some(density)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PenEffectCut<'a> {
    /// Loadable Pen shader position in this projected stack. The next content
    /// capture inspects only positions strictly before this one.
    pub index: usize,
    pub shader: &'a SceneShader,
}

pub struct PenEffectPlan<'a> {
    stages: &'a [SceneEffectStage],
    domain: FragmentDomain,
    blur: PenBlurSigmas,
}

impl<'a> PenEffectPlan<'a> {
    /// Select the Pen compositor only when the shader stages all use Pen
    /// binding cuts. Mixed and native SkSL stacks retain their authored
    /// sequential semantics instead of being reclassified by source text.
    pub fn for_node(node: &'a SceneNode, hidden: Option<&str>) -> Option<Self> {
        if node
            .effect_stack
            .iter()
            .any(|stage| matches!(stage, SceneEffectStage::Shader(_)))
            || !node
                .effect_stack
                .iter()
                .any(|stage| matches!(stage, SceneEffectStage::PenShader(_)))
        {
            return None;
        }
        let visual = visual_bounds(node, hidden)?;
        let local = visual.origin - node.bounds.origin;
        let domain = FragmentDomain::new(
            [node.bounds.size.x, node.bounds.size.y],
            LocalRect {
                origin: [local.x, local.y],
                size: [visual.size.x, visual.size.y],
            },
        )?;
        Some(Self {
            stages: &node.effect_stack,
            domain,
            blur: blur_sigmas(node)?,
        })
    }

    pub fn domain(&self) -> FragmentDomain {
        self.domain
    }

    pub fn capture(&self, scale: PenEffectScale) -> Option<ContentCapture> {
        self.domain.effect_capture(scale.density()?)
    }

    /// One visual crop for all cut positions, including the outer draw, at
    /// the receiving node's untransformed painter origin and current zoom.
    pub fn output_in_painter(&self, logical_origin: Point2D, zoom: f32) -> Option<Rect> {
        let output = self.domain.output();
        let origin = logical_origin + Point2D::new(output.origin[0], output.origin[1]) * zoom;
        let size = Point2D::new(output.size[0], output.size[1]) * zoom;
        [origin.x, origin.y, size.x, size.y]
            .into_iter()
            .all(f32::is_finite)
            .then_some(Rect { origin, size })
            .filter(|rect| rect.size.x > 0.0 && rect.size.y > 0.0)
    }

    pub fn outermost(&self) -> PenEffectCut<'a> {
        self.before(self.stages.len())
            .expect("plan contains a loadable Pen shader")
    }

    /// None means capture ordinary shadows/content and the combined layer
    /// blur. That source draw excludes the root backdrop blur and opacity.
    pub fn before(&self, exclusive: usize) -> Option<PenEffectCut<'a>> {
        self.stages
            .get(..exclusive)?
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, stage)| match stage {
                SceneEffectStage::PenShader(shader) => Some(PenEffectCut { index, shader }),
                _ => None,
            })
    }

    pub fn source_layer_sigma(&self) -> f32 {
        self.blur.layer
    }

    pub fn outer_backdrop_sigma(&self) -> f32 {
        self.blur.backdrop
    }
}

#[cfg(test)]
mod tests;
