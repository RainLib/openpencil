//! Common scene-to-painter bridge for texture-backed effects and fills.

use super::canvas_viewport_image::{image_source_bytes, note_pending_decode};
use super::PaintCx;
use crate::layout_scene::SceneShader;
use crate::render_backend::{TextureBlend, TextureInput, TextureLayer, TextureShader};
use crate::Rect;
use jian_ops_schema::style::ShaderTexture;

pub(super) fn with_layer<T>(
    cx: &mut PaintCx<'_>,
    layer: TextureLayer,
    paint: impl FnOnce(&mut PaintCx<'_>) -> T,
) -> Option<T> {
    let mut paint = Some(paint);
    let mut result = None;
    cx.backend.with_texture_layer(layer, &mut |backend| {
        result = Some(paint.take().expect("texture callback runs once")(
            &mut PaintCx { backend },
        ));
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
    let is_effect = matches!(blend, TextureBlend::Replace);
    let mut children = Vec::with_capacity(shader.textures.len());
    for texture in &shader.textures {
        let input = match &texture.input {
            ShaderTexture::PreviousFill if !is_effect => TextureInput::Source,
            ShaderTexture::Object if is_effect => TextureInput::Source,
            ShaderTexture::Backdrop => TextureInput::Backdrop,
            ShaderTexture::Image { .. } => TextureInput::Image(texture.image_id),
            _ => return false,
        };
        children.push((texture.name.as_str(), input));
    }
    let size = [bounds.size.x / zoom, bounds.size.y / zoom];
    let zoom_value = [zoom];
    let time = [shader
        .sample_time
        .or_else(|| crate::shader_clock::bind_time(&shader.sksl))
        .unwrap_or(0.0)];
    let mut uniforms: Vec<_> = shader
        .uniforms
        .iter()
        .filter(|u| !matches!(u.name.as_str(), "size" | "resolution" | "zoom" | "time"))
        .map(|u| (u.name.as_str(), u.values.as_slice()))
        .collect();
    uniforms.extend([
        ("size", &size[..]),
        ("resolution", &size[..]),
        ("zoom", &zoom_value[..]),
        ("time", &time[..]),
    ]);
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
