//! Execute the R243 full local replay without entering the receiving
//! node's root transform, composition or ancestor clips a second time.

use super::{
    content, node_layers, node_world_rect, shapes, OverlayTransform, PaintNodeHits,
    PaintNodeOptions, PenEffectCut, PenEffectPlan,
};
use crate::{
    layout_scene::{
        Effect, GeneratedShaderInput, NodeKind, SceneEffectStage, SceneNode, SceneShader,
        SceneShaderChild,
    },
    pen_effect_painter::{
        self, PenEffectBackdrop, PenEffectChild, PenEffectComposition, PenEffectDraw,
        PenEffectInput, PenEffectSource, Scope,
    },
    pen_sdf::{ContentCapture, ScaleTranslate},
    render_backend::{TextureComposite, TextureFilter, TextureLayer},
    widgets::{
        texture_paint::{prepare_images, with_layer, DrawUniforms},
        PaintCx,
    },
    ImageBlendMode, Rect, RenderBackend,
};
use jian_ops_schema::style::ShaderTexture;
use op_editor_core::pen_glsl::texture_extent_uniform;
use std::{cell::RefCell, rc::Rc};

pub(super) fn paint<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    transforms: &mut Vec<OverlayTransform>,
    is_hovered: bool,
    hits: &mut PaintNodeHits<'a>,
) -> bool {
    // No scope and mixed/native stacks keep the existing ordered path.
    let Some(scope) = pen_effect_painter::current(cx.backend) else {
        return false;
    };
    let Some(plan) = PenEffectPlan::for_node(node, options.hidden) else {
        return false;
    };
    let zoom = options.zoom;
    let logical = node_world_rect(node, options.viewport_origin, zoom);
    let Some(capture) = plan.capture(scope.scale) else {
        return false;
    };
    let Some(bounds) = plan.output_in_painter(logical.origin, zoom) else {
        return false;
    };
    let Some(raster_map) = capture.painter_to_capture(logical.origin.to_array(), zoom) else {
        return false;
    };
    let backdrop_sigma = plan.outer_backdrop_sigma() * zoom;
    if !backdrop_sigma.is_finite() {
        return false;
    }
    let clip_backdrop = |backend: &mut dyn RenderBackend| {
        node_layers::clip_node_shape(&mut PaintCx { backend }, node, options);
    };
    let (opacity, blend) = node_layers::node_composite(node, options);
    let composition = PenEffectComposition::Outer {
        opacity,
        blend,
        backdrop: (backdrop_sigma > 0.0).then_some(PenEffectBackdrop {
            sigma: backdrop_sigma,
            clip: &clip_backdrop,
        }),
    };
    let job = EffectJob {
        node,
        plan,
        logical,
        bounds,
        capture,
        raster_map,
    };
    if !job.draw(cx, options, scope, job.plan.outermost(), composition) {
        return false;
    }
    hits.collect_effect_children(
        node,
        options,
        transforms,
        is_hovered,
        cx.backend.dpi_scale(),
    );
    true
}

struct EffectJob<'a> {
    node: &'a SceneNode,
    plan: PenEffectPlan<'a>,
    logical: Rect,
    bounds: Rect,
    capture: ContentCapture,
    raster_map: ScaleTranslate,
}

impl EffectJob<'_> {
    fn draw(
        &self,
        cx: &mut PaintCx<'_>,
        options: &PaintNodeOptions<'_, '_>,
        scope: Rc<Scope>,
        cut: PenEffectCut<'_>,
        composition: PenEffectComposition<'_>,
    ) -> bool {
        let shader = cut.shader;
        let Some(children) = ordered_children(shader) else {
            return false;
        };
        let needs_field = children
            .iter()
            .any(|c| c.input == PenEffectInput::SubtreeSdf);
        let needs_object = children.iter().any(|c| c.input == PenEffectInput::Object);
        let field = if needs_field {
            let Some(field) = self.capture.field() else {
                return false;
            };
            Some(field)
        } else {
            None
        };
        let object_extent = self.capture.virtual_extent().map(|e| e.map(|n| n as f32));
        let field_extent = field.map(|f| f.virtual_extent().map(|n| n as f32));

        let builtins = DrawUniforms::new(shader, self.plan.domain().resolution(), options.zoom);
        let mut uniforms = builtins.bind(shader);
        for child in &children {
            let Some(name) = child.extent_uniform.as_deref() else {
                continue;
            };
            uniforms.retain(|(key, _)| *key != name);
            let extent = match child.input {
                PenEffectInput::Object => object_extent.as_ref(),
                PenEffectInput::SubtreeSdf => field_extent.as_ref(),
                // Host measures its independently bound background/image.
                PenEffectInput::Backdrop | PenEffectInput::Image(_) => continue,
            };
            let Some(extent) = extent else { return false };
            uniforms.push((name, extent.as_slice()));
        }
        if !shader.opacity.is_finite() {
            return false;
        }
        prepare_images(cx, shader, self.logical);
        let draw = PenEffectDraw {
            receiver: self.node.id.as_str(),
            cut_index: cut.index,
            bounds: self.bounds,
            logical_origin: self.logical.origin,
            zoom: options.zoom,
            capture: self.capture,
            painter_to_capture: self.raster_map,
            field,
            sksl: &shader.sksl,
            uniforms: &uniforms,
            children: &children,
            shader_opacity: shader.opacity.clamp(0.0, 1.0),
            composition,
        };
        let mut replayed = None;
        let mut replay = |backend: &mut dyn RenderBackend| {
            let success = self.replay(backend, options, &scope, cut.index);
            replayed = Some(success);
            success
        };
        let needs_source = needs_object || needs_field;
        let source = needs_source.then_some(PenEffectSource(&mut replay));
        let drew = scope.painter.draw_pen_effect(cx.backend, &draw, source);
        drew && (!needs_source || replayed == Some(true))
    }

    fn replay(
        &self,
        detached: &mut dyn RenderBackend,
        options: &PaintNodeOptions<'_, '_>,
        receiver_scope: &Rc<Scope>,
        exclusive: usize,
    ) -> bool {
        let Some(scope) = pen_effect_painter::current(detached) else {
            return false;
        };
        if Rc::ptr_eq(&scope, receiver_scope) {
            return false;
        }
        let mut cx = PaintCx { backend: detached };
        if let Some(previous) = self.plan.before(exclusive) {
            // Strictly decreases the same receiver's cut. Neither the
            // visible parent transform nor root composition is replayed.
            return self.draw(
                &mut cx,
                options,
                scope,
                previous,
                PenEffectComposition::Object,
            );
        }
        self.paint_ordinary_source(&mut cx, options)
    }

    fn paint_ordinary_source(
        &self,
        cx: &mut PaintCx<'_>,
        options: &PaintNodeOptions<'_, '_>,
    ) -> bool {
        let child_clips = RefCell::new(Vec::new());
        let local = PaintNodeOptions {
            details: options.details,
            viewport_origin: options.viewport_origin,
            zoom: options.zoom,
            edit_caret: options.edit_caret.clone(), // Draft content, not editor chrome.
            cull: self.bounds,
            reveals: None,
            hovered: None,
            selected: None,
            pen: None,
            hidden: options.hidden,
            now_ms: options.now_ms,
            generating_descendant_ids: None,
            generation_accent: None,
            queued_shell_ids: None,
            mask_source: options.mask_source,
            show_video_badge: false,
            suppress_node_composite_id: None,
            fast_interaction: false,
            clean_scene: true,
            detached_effect_source: true,
            child_clips: &child_clips,
        };
        let sigma = self.plan.source_layer_sigma() * local.zoom;
        if !sigma.is_finite() {
            return false;
        }
        let shadows: Vec<_> = self
            .node
            .effect_stack
            .iter()
            .filter_map(|stage| match stage {
                SceneEffectStage::Ordinary(effect @ Effect::DropShadow(_)) => Some(*effect),
                _ => None,
            })
            .collect();
        let own_shadow_supported = matches!(
            self.node.kind,
            NodeKind::Frame | NodeKind::Rect | NodeKind::Ellipse
        );
        if !own_shadow_supported
            && shadows.iter().any(|e| {
                matches!(e, Effect::DropShadow(shadow) if !shadow.inner && shadow.color.a > 0.0)
            })
        {
            // The ordinary own-shape shadow painter has no such caster.
            // Keep the old ordered path instead of losing the shadow or
            // using the whole subtree as a different silhouette.
            return false;
        }
        let contents = |cx: &mut PaintCx<'_>| {
            if own_shadow_supported {
                let capture_scale = self.raster_map.scale[0];
                shapes::paint_own_drop_shadows(
                    cx,
                    self.node,
                    self.logical,
                    local.zoom,
                    capture_scale,
                    &shadows,
                );
            }
            content::paint_contents_with_effects(
                cx,
                self.node,
                &local,
                &mut Vec::new(),
                false,
                &mut PaintNodeHits::default(),
                Some(&shadows),
            );
        };

        if sigma > 0.0 {
            // Keep a sampleable base when a descendant needs its own local
            // backdrop. A legacy saveLayer hides those pixels from snapshots.
            if content::painted_children(self.node)
                .iter()
                .any(|c| c.needs_shader_backdrop)
            {
                let layer = TextureLayer {
                    bounds: Some(self.bounds),
                    backdrop: false,
                    composite: TextureComposite::Color {
                        opacity: 1.0,
                        mode: ImageBlendMode::Normal,
                    },
                };
                return with_layer(cx, layer, |cx| {
                    contents(cx);
                    cx.backend
                        .apply_texture_filter(self.bounds, TextureFilter::Blur { sigma });
                })
                .is_some();
            }
            cx.backend.push_blur_layer(sigma);
        }
        contents(cx);
        if sigma > 0.0 {
            cx.backend.restore();
        }
        true
    }
}

fn ordered_children(shader: &SceneShader) -> Option<Vec<PenEffectChild<'_>>> {
    let mut children: Vec<PenEffectChild<'_>> = Vec::new();
    for (position, slot) in shader.child_slots().enumerate() {
        let (name, input) = match slot {
            SceneShaderChild::Authored(texture) => {
                let input = match &texture.input {
                    ShaderTexture::Object => PenEffectInput::Object,
                    ShaderTexture::Backdrop => PenEffectInput::Backdrop,
                    ShaderTexture::Image { .. } => PenEffectInput::Image(texture.image_id),
                    ShaderTexture::PreviousFill => return None,
                };
                (&texture.name, input)
            }
            SceneShaderChild::Generated(slot)
                if slot.position == position && slot.input == GeneratedShaderInput::SubtreeSdf =>
            {
                (&slot.name, PenEffectInput::SubtreeSdf)
            }
            SceneShaderChild::Generated(_) => return None,
        };
        if name.is_empty() || children.iter().any(|child| child.name == name.as_str()) {
            return None;
        }
        children.push(PenEffectChild {
            name,
            input,
            extent_uniform: texture_extent_uniform(&shader.sksl, name),
        });
    }
    Some(children)
}

#[cfg(test)]
mod tests;
