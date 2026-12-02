//! Apply the shadow's own blender without flattening the parent into the
//! source read by subsequent effects. One compatible scratch holds the mask.

use super::super::skia::{to_sk_rect, to_skia_blend_mode};
use super::TextureTarget;
use crate::backend::NativeBackend;
use op_editor_ui::render_backend::ORDERED_SHADOW_BLEND_SKSL;
use op_editor_ui::{ImageBlendMode, Rect};
use skia_safe::{
    image_filters, BlendMode, Blender, Canvas, Color, Color4f, FilterMode, Image, ImageInfo,
    Matrix, MipmapMode, Paint, SamplingOptions, Shader, TileMode, Vector,
};

pub(super) struct ShadowSpec {
    pub offset: Vector,
    pub sigma: (f32, f32),
    pub ink: Color4f,
    pub blend_mode: ImageBlendMode,
}

pub(super) fn blend(
    backend: &mut NativeBackend,
    canvas: &Canvas,
    bounds: Rect,
    target: &TextureTarget,
    source: &Image,
    spec: ShadowSpec,
) -> Option<()> {
    let parent = target.parent_pixels.as_ref()?;
    let mode = to_skia_blend_mode(spec.blend_mode)?;
    let filter =
        image_filters::drop_shadow_only(spec.offset, spec.sigma, spec.ink, None, None, None)?;
    let mut paint = Paint::default();
    paint.set_image_filter(filter);
    let info = ImageInfo::new_n32_premul(source.dimensions(), canvas.image_info().color_space());
    let mut scratch = canvas.new_surface(&info, None)?;
    scratch.canvas().clear(Color::TRANSPARENT);
    scratch
        .canvas()
        .draw_image(source, (0.0, 0.0), Some(&paint));
    let shadow = scratch.image_snapshot();
    let parent_local = Matrix::translate((
        -(target.origin_in_parent.x as f32),
        -(target.origin_in_parent.y as f32),
    ));
    let program = backend.build_texture_shader(
        ORDERED_SHADOW_BLEND_SKSL,
        &[(
            "additive",
            &[if mode == BlendMode::Plus { 1.0 } else { 0.0 }],
        )],
        vec![
            ("objectMap", device_shader(source, None)?.into()),
            ("shadowMap", device_shader(&shadow, None)?.into()),
            (
                "parentMap",
                device_shader(parent, Some(&parent_local))?.into(),
            ),
            ("shadowBlend", Blender::mode(mode).into()),
        ],
        &Matrix::new_identity(),
    )?;
    paint
        .set_image_filter(None)
        .set_shader(program)
        .set_blend_mode(BlendMode::Src);
    let save = canvas.save();
    canvas.clip_rect(to_sk_rect(bounds), None, Some(false));
    canvas.reset_matrix();
    canvas.draw_rect(
        skia_safe::Rect::from_xywh(0.0, 0.0, source.width() as f32, source.height() as f32),
        &paint,
    );
    canvas.restore_to_count(save);
    Some(())
}

fn device_shader(image: &Image, matrix: Option<&Matrix>) -> Option<Shader> {
    image.to_shader(
        (TileMode::Decal, TileMode::Decal),
        SamplingOptions::new(FilterMode::Nearest, MipmapMode::None),
        matrix,
    )
}

#[cfg(test)]
#[path = "frame_texture_shadow_tests.rs"]
mod tests;
