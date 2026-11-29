//! Dense device-space staging only for the final authored backdrop blur.
//! Unlike Object/SDF, this tile is bounded by the visible output device.

use super::{
    color_snapshot, color_surface, FillTarget, FrameRenderer, LowerScene, NativeFrameBackend,
};
use op_editor_ui::pen_effect_painter::PenEffectBackdrop;
use skia_safe::{image_filters, Canvas, Color, IRect, Matrix, Paint, Rect, RoundOut, TileMode};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    target: &FillTarget,
    canvas: &Canvas,
    lower: &LowerScene,
    backdrop: &PenEffectBackdrop<'_>,
    bounds: Rect,
    ctm: &Matrix,
    ink: &Paint,
    composite: &Paint,
) -> Option<()> {
    let image = lower.snapshot(canvas)?;
    let x = ctm.map_vector((backdrop.sigma, 0.0)).length();
    let y = ctm.map_vector((0.0, backdrop.sigma)).length();
    if !x.is_finite() || !y.is_finite() || x <= 0.0 || y <= 0.0 {
        return None;
    }
    let blur = image_filters::blur((x, y), TileMode::Decal, None, None)?;
    let (rect, _) = ctm.map_rect(bounds);
    if !rect.is_finite() || rect.is_empty() {
        return None;
    }
    let Some(region) = IRect::intersect(&canvas.device_clip_bounds()?, &rect.round_out()) else {
        return Some(());
    };
    if i64::from(region.width()) * i64::from(region.height()) > 16_777_216 {
        return None;
    }
    let mut surface = color_surface(canvas, region.size())?;
    let offset = (region.left as f32, region.top as f32);
    let mut matrix = *ctm;
    matrix.post_translate((-offset.0, -offset.1));
    let staging = surface.canvas();
    staging.clear(Color::TRANSPARENT).set_matrix(&matrix.into());
    let restore = staging.save();
    {
        // Only the blur gets the silhouette clip. The shader still
        // covers the entire visual rectangle, including its padding.
        let mut frame = NativeFrameBackend {
            be: FrameRenderer::Shared(&target.resources),
            canvas: staging,
            texture: None,
            generated_fill: None,
        };
        (backdrop.clip)(&mut frame);
    }
    staging.reset_matrix();
    let mut paint = Paint::default();
    paint.set_image_filter(blur);
    staging.draw_image(image, (-offset.0, -offset.1), Some(&paint));
    staging.restore_to_count(restore);
    staging.draw_rect(bounds, ink);
    let result = color_snapshot(&mut surface)?;

    let restore = canvas.save();
    canvas.reset_matrix();
    canvas.draw_image(result, offset, Some(composite));
    canvas.restore_to_count(restore);
    Some(())
}
