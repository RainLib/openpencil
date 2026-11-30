//! CanvasKit encoding of the shared painter's texture operations.

use super::bindings::{set_texture_pipeline_factory, texture_pipeline_factory, OpCk};
use super::convert::image_blend_mode_code;
use super::ops::flatten_shader_uniforms;
use super::CanvasKitBackend;
use op_editor_ui::render_backend::{
    TextureBlend, TextureComposite, TextureFilter, TextureInput, TextureLayer, TextureShader,
};
use op_editor_ui::{Color, Rect, RenderBackend};

pub(super) fn install_factory() {
    set_texture_pipeline_factory(
        &texture_pipeline_factory(),
        &super::shader_sources::source("ordered_shadow_blend"),
    );
}

impl CanvasKitBackend {
    pub(super) fn paint_texture_layer(
        &mut self,
        layer: TextureLayer,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> bool {
        let bounds = layer.bounds.unwrap_or(Rect::xywh(0.0, 0.0, 0.0, 0.0));
        if !self.ck.begin_texture_layer(
            layer.bounds.is_some(),
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.x,
            bounds.size.y,
            layer.backdrop,
        ) {
            return false;
        }
        #[cfg(all(feature = "canvaskit", target_arch = "wasm32"))]
        self.paint_pen_color_target(
            matches!(layer.composite, TextureComposite::Color { .. }),
            paint,
        );
        #[cfg(not(all(feature = "canvaskit", target_arch = "wasm32")))]
        paint(self);
        let (opacity, mode, mask) = match layer.composite {
            TextureComposite::Color { opacity, mode } => (opacity, image_blend_mode_code(mode), 0),
            TextureComposite::Mask { luminance } => (1.0, 0, if luminance { 2 } else { 1 }),
        };
        self.ck.finish_texture_layer(opacity, mode, mask);
        true
    }
}

pub(super) fn draw_shader(ck: &OpCk, pass: &TextureShader<'_>) -> bool {
    let (names, values, arities) = flatten_shader_uniforms(pass.uniforms);
    let mut texture_extents = None;
    let inputs: Vec<_> = pass
        .children
        .iter()
        .enumerate()
        .flat_map(|(i, (name, input))| {
            if let Some(extent) = op_editor_core::pen_glsl::texture_extent_uniform(pass.sksl, name)
            {
                texture_extents
                    .get_or_insert_with(js_sys::Array::new)
                    .set(i as u32, extent.into());
            }
            match *input {
                TextureInput::Source => [0, 0, 0],
                TextureInput::Backdrop => [1, 0, 0],
                TextureInput::Image(id) => [2, id as u32, (id >> 32) as u32],
            }
        })
        .collect();
    let blend = match pass.blend {
        TextureBlend::Replace => -1,
        TextureBlend::Color(mode) => i32::from(image_blend_mode_code(mode)),
    };
    let b = pass.bounds;
    ck.draw_texture_shader(
        b.origin.x,
        b.origin.y,
        b.size.x,
        b.size.y,
        pass.zoom,
        pass.sksl,
        &names,
        &values,
        &arities,
        &inputs,
        pass.opacity,
        blend,
        texture_extents,
    )
}

pub(super) fn apply_filter(ck: &OpCk, b: Rect, filter: TextureFilter) {
    let (kind, sigma, dx, dy, color, mode) = match filter {
        TextureFilter::Blur { sigma } => (0, sigma, 0.0, 0.0, Color::TRANSPARENT, 0),
        TextureFilter::BackdropBlur { sigma } => (1, sigma, 0.0, 0.0, Color::TRANSPARENT, 0),
        TextureFilter::Shadow {
            dx,
            dy,
            sigma,
            color,
            blend_mode,
        } => (2, sigma, dx, dy, color, image_blend_mode_code(blend_mode)),
    };
    ck.filter_texture_layer(
        b.origin.x, b.origin.y, b.size.x, b.size.y, kind, sigma, dx, dy, color.r, color.g, color.b,
        color.a, mode,
    );
}
