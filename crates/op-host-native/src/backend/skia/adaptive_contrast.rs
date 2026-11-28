//! Direct sRGB destination blending for the editor's coverage mask.

use super::{runtime_uniforms, to_sk_rect, NativeBackend};
use op_editor_ui::{render_backend::ADAPTIVE_CONTRAST_BLENDER_SKSL, Rect};
use skia_safe::{Canvas, Matrix, Paint, RuntimeEffect};

impl NativeBackend {
    pub(in crate::backend) fn try_fill_adaptive_contrast_mask(
        &mut self,
        canvas: &Canvas,
        rect: Rect,
        mask_sksl: &'static str,
        uniforms: &[(&str, &[f32])],
        opacity: f32,
    ) -> bool {
        let bounds = to_sk_rect(rect);
        if !(opacity > 0.0 && opacity <= 1.0)
            || !bounds.is_finite()
            || bounds.is_empty()
            || canvas
                .image_info()
                .color_space()
                .is_some_and(|space| !space.is_srgb())
        {
            return false;
        }
        // Native editor targets are tagged sRGB. Untagged targets are
        // treated as sRGB; reject other encodings instead of mixing in them.
        let Ok(effect) = self.adaptive_contrast_effect.get_or_insert_with(|| {
            RuntimeEffect::make_for_blender(ADAPTIVE_CONTRAST_BLENDER_SKSL, None)
        }) else {
            return false;
        };
        let data = runtime_uniforms::pack(effect, &[("opacity", &[opacity])]);
        let Some(blender) = effect.make_blender(data, None) else {
            return false;
        };
        let local = Matrix::translate((rect.origin.x, rect.origin.y));
        let Some(mask) = self.build_texture_shader(mask_sksl, uniforms, Vec::new(), &local) else {
            return false;
        };

        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_shader(mask)
            .set_blender(blender);
        canvas.draw_rect(bounds, &paint);
        true
    }
}

#[cfg(test)]
#[path = "adaptive_contrast_tests.rs"]
mod tests;
