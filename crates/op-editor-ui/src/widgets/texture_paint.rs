//! Common scene-to-painter bridge for texture-backed effects and fills.

use super::canvas_viewport_image::{image_source_bytes, note_pending_decode};
use super::pen_sdf_fill::FillSdfPlan;
use super::PaintCx;
use crate::layout_scene::{
    GeneratedShaderInput, SceneShader, SceneShaderChild, SceneShaderTexture,
};
use crate::pen_sdf_painter::{self, FillShaderChild, FillShaderInput, GeneratedFill};
use crate::render_backend::{TextureBlend, TextureInput, TextureLayer, TextureShader};
use crate::{ImageBlendMode, Rect};
use jian_ops_schema::style::ShaderTexture;
use op_editor_core::pen_glsl::texture_extent_uniform;

pub(super) fn with_layer<T>(
    cx: &mut PaintCx<'_>,
    layer: TextureLayer,
    paint: impl FnOnce(&mut PaintCx<'_>) -> T,
) -> Option<T> {
    let mut paint = Some(paint);
    let mut result = None;
    crate::pen_effect_painter::without_painter(|| {
        pen_sdf_painter::without_painter(|| {
            cx.backend.with_texture_layer(layer, &mut |backend| {
                result = Some(paint.take().expect("texture callback runs once")(
                    &mut PaintCx { backend },
                ));
            });
        });
    });
    result
}

/// Ask the existing image pipeline to decode before attempting allocation.
/// Headless export discovers assets on a 1×1 surface, where a real texture
/// capture often cannot intersect the device clip at all.
pub(super) fn prepare_images(cx: &mut PaintCx<'_>, shader: &SceneShader, bounds: Rect) {
    for texture in &shader.textures {
        let ShaderTexture::Image { url } = &texture.input else {
            continue;
        };
        let id = texture.image_id;
        if cx.backend.image_resident(id) {
            continue;
        }
        let Some(bytes) = image_source_bytes(url.as_ref(), id) else {
            continue;
        };
        let edge =
            ((bounds.size.x.max(bounds.size.y) * cx.backend.dpi_scale()).ceil() as u32).max(1);
        if !cx.backend.image_decoded(id, &bytes, edge) {
            note_pending_decode(id, edge);
        }
    }
}

fn texture_inputs(shader: &SceneShader, is_effect: bool) -> Option<Vec<(&str, TextureInput)>> {
    let mut children = Vec::with_capacity(shader.textures.len());
    for child in shader.child_slots() {
        let texture = match child {
            SceneShaderChild::Authored(texture) => texture,
            // This is the ordinary texture entry point. Dropping the slot
            // would misbind later children.
            SceneShaderChild::Generated(_) => return None,
        };
        let input = authored_input(texture, is_effect)?;
        children.push((texture.name.as_str(), input));
    }
    Some(children)
}

fn authored_input(texture: &SceneShaderTexture, is_effect: bool) -> Option<TextureInput> {
    match &texture.input {
        ShaderTexture::PreviousFill if !is_effect => Some(TextureInput::Source),
        ShaderTexture::Object if is_effect => Some(TextureInput::Source),
        ShaderTexture::Backdrop => Some(TextureInput::Backdrop),
        ShaderTexture::Image { .. } => Some(TextureInput::Image(texture.image_id)),
        ShaderTexture::PreviousFill | ShaderTexture::Object => None,
    }
}

pub(super) struct DrawUniforms {
    size: [f32; 2],
    zoom: [f32; 1],
    time: [f32; 1],
}

impl DrawUniforms {
    pub(super) fn new(shader: &SceneShader, size: [f32; 2], zoom: f32) -> Self {
        Self {
            size,
            zoom: [zoom],
            time: [shader
                .sample_time
                .or_else(|| crate::shader_clock::bind_time(&shader.sksl))
                .unwrap_or(0.0)],
        }
    }

    pub(super) fn bind<'a>(&'a self, shader: &'a SceneShader) -> Vec<(&'a str, &'a [f32])> {
        let mut uniforms: Vec<_> = shader
            .uniforms
            .iter()
            .filter(|u| !matches!(u.name.as_str(), "size" | "resolution" | "zoom" | "time"))
            .map(|u| (u.name.as_str(), u.values.as_slice()))
            .collect();
        uniforms.extend([
            ("size", &self.size[..]),
            ("resolution", &self.size[..]),
            ("zoom", &self.zoom[..]),
            ("time", &self.time[..]),
        ]);
        uniforms
    }
}

pub(super) fn paint_shader(
    cx: &mut PaintCx<'_>,
    shader: &SceneShader,
    bounds: Rect,
    zoom: f32,
    blend: TextureBlend,
) -> bool {
    if !zoom.is_finite() || zoom <= 0.0 || bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
        return false;
    }
    let Some(children) = texture_inputs(shader, matches!(blend, TextureBlend::Replace)) else {
        return false;
    };
    let builtins = DrawUniforms::new(shader, [bounds.size.x / zoom, bounds.size.y / zoom], zoom);
    let uniforms = builtins.bind(shader);
    cx.backend.draw_texture_shader(&TextureShader {
        bounds,
        zoom,
        sksl: &shader.sksl,
        uniforms: &uniforms,
        children: &children,
        opacity: shader.opacity,
        blend,
    })
}

pub(super) fn accepts_fill_geometry(shader: &SceneShader) -> bool {
    !shader.generated_textures.is_empty()
        && shader
            .generated_textures
            .iter()
            .all(|slot| slot.input == GeneratedShaderInput::GeometrySdf)
        && shader
            .textures
            .iter()
            .all(|child| authored_input(child, false).is_some())
}

pub(super) fn generated_fill_uses_capture(shader: &SceneShader) -> bool {
    shader.textures.iter().any(|texture| {
        matches!(
            texture.input,
            ShaderTexture::PreviousFill | ShaderTexture::Backdrop
        )
    })
}

pub(super) fn paint_generated_fill(
    cx: &mut PaintCx<'_>,
    shader: &SceneShader,
    bounds: Rect,
    zoom: f32,
    blend: ImageBlendMode,
    plan: &FillSdfPlan<'_>,
) -> bool {
    if !zoom.is_finite()
        || zoom <= 0.0
        || !zoom.recip().is_finite()
        || !bounds.origin.is_finite()
        || !bounds.size.is_finite()
        || bounds.size.min_element() <= 0.0
    {
        return false;
    }
    let Some(scope) = pen_sdf_painter::current(cx.backend) else {
        return false;
    };
    let mut children = Vec::new();
    for (position, child) in shader.child_slots().enumerate() {
        let (name, input) = match child {
            SceneShaderChild::Authored(texture) => {
                let Some(input) = authored_input(texture, false) else {
                    return false;
                };
                (&texture.name, FillShaderInput::Authored(input))
            }
            SceneShaderChild::Generated(texture)
                if texture.input == GeneratedShaderInput::GeometrySdf
                    && texture.position == position =>
            {
                (&texture.name, FillShaderInput::GeometrySdf)
            }
            SceneShaderChild::Generated(_) => return false,
        };
        children.push(FillShaderChild {
            name,
            input,
            extent_uniform: texture_extent_uniform(&shader.sksl, name),
        });
    }
    let builtins = DrawUniforms::new(shader, plan.domain().resolution(), zoom);
    let extent = plan.binding().virtual_extent().map(|n| n as f32);
    let mut uniforms = builtins.bind(shader);
    for child in &children {
        if let (FillShaderInput::GeometrySdf, Some(name)) = (child.input, &child.extent_uniform) {
            uniforms.retain(|(key, _)| *key != name.as_str());
            uniforms.push((name, &extent));
        }
    }
    let draw = GeneratedFill {
        bounds,
        zoom,
        plan,
        sksl: &shader.sksl,
        uniforms: &uniforms,
        children: &children,
        opacity: shader.opacity,
        blend,
    };
    cx.backend.save();
    plan.clip_output(cx.backend, bounds, zoom);
    let painted = scope.painter.draw_generated_fill(cx.backend, &draw);
    cx.backend.restore();
    painted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_scene::{
        GeneratedShaderInput, SceneGeneratedShaderTexture, SceneShaderTexture,
    };

    #[test]
    fn unavailable_sdf_does_not_shift_or_substitute_any_child() {
        let mut shader = SceneShader {
            sample_time: None,
            sksl: String::new(),
            uniforms: Vec::new(),
            textures: vec![
                SceneShaderTexture {
                    name: "object".into(),
                    input: ShaderTexture::Object,
                    image_id: 0,
                },
                SceneShaderTexture {
                    name: "backdrop".into(),
                    input: ShaderTexture::Backdrop,
                    image_id: 0,
                },
            ],
            generated_textures: Vec::new(),
            opacity: 1.0,
            fallback: crate::Color::BLACK,
        };
        assert!(matches!(
            texture_inputs(&shader, true).as_deref(),
            Some([
                ("object", TextureInput::Source),
                ("backdrop", TextureInput::Backdrop)
            ])
        ));
        shader.generated_textures.push(SceneGeneratedShaderTexture {
            position: 1,
            name: "field".into(),
            input: GeneratedShaderInput::SubtreeSdf,
        });
        assert!(texture_inputs(&shader, true).is_none());

        shader.textures.clear();
        shader.generated_textures[0].position = 0;
        shader.generated_textures[0].input = GeneratedShaderInput::GeometrySdf;
        assert!(texture_inputs(&shader, false).is_none());
    }
}
