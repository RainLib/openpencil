use super::{to_sk_rect, NativeBackend};
use op_editor_ui::render_backend::LINEAR_BURN_SKSL;
use op_editor_ui::{ImageBlendMode, Rect};
use skia_safe::{BlendMode, Blender, Data, Paint, RuntimeEffect};
use std::sync::OnceLock;

impl NativeBackend {
    /// Isolate subsequent draws and composite the finished layer with `mode`.
    pub fn push_blend_layer(&self, canvas: &skia_safe::Canvas, mode: ImageBlendMode) {
        if mode == ImageBlendMode::Normal {
            canvas.save();
            return;
        }
        let mut paint = skia_safe::Paint::default();
        set_color_blend(&mut paint, mode);
        canvas.save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&paint));
    }

    /// Begin a bounded, always-isolated layer that applies opacity and blend
    /// exactly once when restored. Even opaque source-over uses saveLayer:
    /// callers rely on the transparent intermediate backdrop for fill blends.
    pub fn push_composite_layer(
        &self,
        canvas: &skia_safe::Canvas,
        bounds: Rect,
        opacity: f32,
        mode: ImageBlendMode,
    ) {
        let bounds = to_sk_rect(bounds);
        let mut paint = skia_safe::Paint::default();
        paint.set_alpha_f(opacity.clamp(0.0, 1.0));
        set_color_blend(&mut paint, mode);
        let rec = skia_safe::canvas::SaveLayerRec::default()
            .bounds(&bounds)
            .paint(&paint);
        canvas.save_layer(&rec);
    }

    /// Assemble subsequent mask-source draws in isolation and apply the
    /// finished source to the already-isolated sibling content with DstIn.
    pub fn push_mask_source_layer(&self, canvas: &skia_safe::Canvas, luminance: bool) {
        let mut paint = skia_safe::Paint::default();
        paint.set_blend_mode(skia_safe::BlendMode::DstIn);
        if luminance {
            paint.set_color_filter(skia_safe::ColorFilter::luma());
        }
        canvas.save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&paint));
    }
}

pub(in crate::backend) fn set_color_blend(paint: &mut Paint, mode: ImageBlendMode) {
    if let Some(mode) = to_skia_blend_mode(mode) {
        paint.set_blend_mode(mode);
        return;
    }
    static BURN: OnceLock<Option<Blender>> = OnceLock::new();
    let blender = BURN.get_or_init(|| {
        RuntimeEffect::make_for_blender(LINEAR_BURN_SKSL, None)
            .ok()?
            .make_blender(Data::new_empty(), None)
    });
    paint.set_blender(blender.clone());
}

pub(in crate::backend) fn to_skia_blend_mode(mode: ImageBlendMode) -> Option<BlendMode> {
    Some(match mode {
        ImageBlendMode::Normal => BlendMode::SrcOver,
        ImageBlendMode::Darken => BlendMode::Darken,
        ImageBlendMode::Multiply => BlendMode::Multiply,
        ImageBlendMode::Screen => BlendMode::Screen,
        ImageBlendMode::Overlay => BlendMode::Overlay,
        ImageBlendMode::Lighten => BlendMode::Lighten,
        ImageBlendMode::Difference => BlendMode::Difference,
        ImageBlendMode::Hue => BlendMode::Hue,
        ImageBlendMode::Saturation => BlendMode::Saturation,
        ImageBlendMode::Color => BlendMode::Color,
        ImageBlendMode::Luminosity => BlendMode::Luminosity,
        ImageBlendMode::SoftLight => BlendMode::SoftLight,
        ImageBlendMode::ColorDodge => BlendMode::ColorDodge,
        ImageBlendMode::ColorBurn => BlendMode::ColorBurn,
        ImageBlendMode::HardLight => BlendMode::HardLight,
        ImageBlendMode::Exclusion => BlendMode::Exclusion,
        ImageBlendMode::LinearBurn => return None,
        ImageBlendMode::LinearDodge => BlendMode::Plus,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(surface: &mut skia_safe::Surface, x: i32, y: i32) -> skia_safe::Color {
        surface
            .image_snapshot()
            .peek_pixels()
            .expect("raster pixels")
            .get_color((x, y))
    }

    #[test]
    fn composite_layer_applies_group_opacity_once_across_overlapping_draws() {
        let backend = NativeBackend::with_dpi(1.0);
        let mut surface = skia_safe::surfaces::raster_n32_premul((20, 20)).unwrap();
        surface.canvas().clear(skia_safe::Color::TRANSPARENT);
        let bounds = Rect::xywh(0.0, 0.0, 20.0, 20.0);
        backend.push_composite_layer(surface.canvas(), bounds, 0.5, ImageBlendMode::Normal);
        let red = skia_safe::Paint::new(skia_safe::Color4f::new(1.0, 0.0, 0.0, 1.0), None);
        let blue = skia_safe::Paint::new(skia_safe::Color4f::new(0.0, 0.0, 1.0, 1.0), None);
        surface.canvas().draw_rect(to_sk_rect(bounds), &red);
        surface
            .canvas()
            .draw_rect(skia_safe::Rect::from_xywh(10.0, 0.0, 10.0, 20.0), &blue);
        surface.canvas().restore();

        let left = pixel(&mut surface, 5, 10);
        let overlap = pixel(&mut surface, 15, 10);
        assert!((120..=136).contains(&left.a()));
        assert!((120..=136).contains(&overlap.a()));
    }

    #[test]
    fn extended_blend_modes_map_directly_to_skia() {
        for (scene, skia) in [
            (ImageBlendMode::SoftLight, skia_safe::BlendMode::SoftLight),
            (ImageBlendMode::ColorDodge, skia_safe::BlendMode::ColorDodge),
            (ImageBlendMode::ColorBurn, skia_safe::BlendMode::ColorBurn),
            (ImageBlendMode::HardLight, skia_safe::BlendMode::HardLight),
            (ImageBlendMode::Exclusion, skia_safe::BlendMode::Exclusion),
        ] {
            assert_eq!(to_skia_blend_mode(scene), Some(skia));
        }
    }

    #[test]
    fn linear_burn_uses_overlap_and_linear_dodge_adds_premultiplied_colors() {
        let backend = NativeBackend::with_dpi(1.0);
        let bounds = Rect::xywh(0.0, 0.0, 16.0, 12.0);
        let source = Paint::new(skia_safe::Color4f::new(0.55, 0.75, 0.50, 0.60), None);
        let backdrop = Paint::new(skia_safe::Color4f::new(0.80, 0.45, 0.10, 0.50), None);
        for (mode, expected) in [
            (ImageBlendMode::LinearBurn, [137, 120, 54, 204]),
            (ImageBlendMode::LinearDodge, [186, 172, 89, 255]),
        ] {
            let mut surface = skia_safe::surfaces::raster_n32_premul((16, 12)).unwrap();
            surface.canvas().clear(skia_safe::Color::TRANSPARENT);
            surface
                .canvas()
                .draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, 8.0, 12.0), &backdrop);
            backend.push_composite_layer(surface.canvas(), bounds, 1.0, mode);
            surface.canvas().draw_rect(to_sk_rect(bounds), &source);
            surface.canvas().restore();
            for (x, expected) in [(4, expected), (12, [140, 191, 128, 153])] {
                let color = pixel(&mut surface, x, 6);
                let got = [color.r(), color.g(), color.b(), color.a()];
                assert!(
                    got.into_iter()
                        .zip(expected)
                        .all(|(byte, expected)| byte.abs_diff(expected) <= 3),
                    "{mode:?} at x={x}: {got:?} vs {expected:?}",
                );
            }
        }
    }

    #[test]
    fn outer_layer_keeps_inner_blend_from_sampling_canvas_backdrop() {
        let backend = NativeBackend::with_dpi(1.0);
        let mut surface = skia_safe::surfaces::raster_n32_premul((20, 20)).unwrap();
        surface.canvas().clear(skia_safe::Color::BLUE);
        let bounds = Rect::xywh(0.0, 0.0, 20.0, 20.0);
        backend.push_composite_layer(surface.canvas(), bounds, 1.0, ImageBlendMode::Normal);
        backend.push_composite_layer(surface.canvas(), bounds, 1.0, ImageBlendMode::Multiply);
        let red = skia_safe::Paint::new(skia_safe::Color4f::new(1.0, 0.0, 0.0, 1.0), None);
        surface.canvas().draw_rect(to_sk_rect(bounds), &red);
        surface.canvas().restore();
        surface.canvas().restore();

        let center = pixel(&mut surface, 10, 10);
        assert!(
            center.r() > 240,
            "isolated fill should remain red: {center:?}"
        );
        assert!(
            center.b() < 16,
            "canvas blue must not enter blend: {center:?}"
        );
    }

    #[test]
    fn alpha_mask_layer_preserves_backdrop_and_masks_only_isolated_content() {
        let backend = NativeBackend::with_dpi(1.0);
        let mut surface = skia_safe::surfaces::raster_n32_premul((20, 10)).unwrap();
        surface.canvas().clear(skia_safe::Color::BLUE);
        let bounds = Rect::xywh(0.0, 0.0, 20.0, 10.0);
        backend.push_composite_layer(surface.canvas(), bounds, 1.0, ImageBlendMode::Normal);
        let red = skia_safe::Paint::new(skia_safe::Color4f::new(1.0, 0.0, 0.0, 1.0), None);
        surface.canvas().draw_rect(to_sk_rect(bounds), &red);
        backend.push_mask_source_layer(surface.canvas(), false);
        let half = skia_safe::Paint::new(skia_safe::Color4f::new(1.0, 1.0, 1.0, 0.5), None);
        surface
            .canvas()
            .draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, 10.0, 10.0), &half);
        surface.canvas().restore();
        surface.canvas().restore();

        let left = pixel(&mut surface, 5, 5);
        let right = pixel(&mut surface, 15, 5);
        assert!(
            left.r() > 110 && left.b() > 110,
            "half red over blue: {left:?}"
        );
        assert!(
            right.b() > 240 && right.r() < 16,
            "backdrop survives: {right:?}"
        );
    }

    #[test]
    fn luminance_mask_converts_black_and_white_to_alpha_before_dst_in() {
        let backend = NativeBackend::with_dpi(1.0);
        let mut surface = skia_safe::surfaces::raster_n32_premul((20, 10)).unwrap();
        surface.canvas().clear(skia_safe::Color::TRANSPARENT);
        let bounds = Rect::xywh(0.0, 0.0, 20.0, 10.0);
        backend.push_composite_layer(surface.canvas(), bounds, 1.0, ImageBlendMode::Normal);
        let red = skia_safe::Paint::new(skia_safe::Color4f::new(1.0, 0.0, 0.0, 1.0), None);
        surface.canvas().draw_rect(to_sk_rect(bounds), &red);
        backend.push_mask_source_layer(surface.canvas(), true);
        let white = skia_safe::Paint::new(skia_safe::Color4f::new(1.0, 1.0, 1.0, 1.0), None);
        let black = skia_safe::Paint::new(skia_safe::Color4f::new(0.0, 0.0, 0.0, 1.0), None);
        surface
            .canvas()
            .draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, 10.0, 10.0), &white);
        surface
            .canvas()
            .draw_rect(skia_safe::Rect::from_xywh(10.0, 0.0, 10.0, 10.0), &black);
        surface.canvas().restore();
        surface.canvas().restore();

        assert!(pixel(&mut surface, 5, 5).a() > 240);
        assert!(pixel(&mut surface, 15, 5).a() < 16);
    }
}
