use super::*;
use crate::backend::NativeFrameBackend;
use op_editor_ui::render_backend::{
    TextureBlend, TextureComposite, TextureFilter, TextureInput, TextureLayer, TextureShader,
};
use op_editor_ui::{Color, RenderBackend};
use skia_safe::{surfaces, Surface};

const BOUNDS: Rect = Rect::xywh(16.0, 18.0, 62.0, 44.0);
const INK: Color = Color {
    r: 0.82,
    g: 0.29,
    b: 0.63,
    a: 0.62,
};
const COPY: &str = "uniform shader prior; half4 main(float2 p) { return prior.eval(p); }";
const FIRST: &str =
    "uniform shader prior; half4 main(float2 p) { return prior.eval(p - float2(5.0, 0.0)); }";
const LAST: &str =
    "uniform shader prior; half4 main(float2 p) { return prior.eval(p + float2(10.0, 0.0)); }";

fn texture(
    backend: &mut dyn RenderBackend,
    bounds: Option<Rect>,
    backdrop: bool,
    mut paint: impl FnMut(&mut dyn RenderBackend),
) {
    assert!(backend.with_texture_layer(
        TextureLayer {
            bounds,
            backdrop,
            composite: TextureComposite::Color {
                opacity: 1.0,
                mode: ImageBlendMode::Normal,
            }
        },
        &mut paint,
    ));
}

fn stage(backend: &mut dyn RenderBackend, source: &str) {
    assert!(backend.draw_texture_shader(&TextureShader {
        bounds: BOUNDS,
        zoom: 1.0,
        sksl: source,
        uniforms: &[],
        children: &[("prior", TextureInput::Source)],
        opacity: 1.0,
        blend: TextureBlend::Replace,
    }));
}

fn paint(
    mut surface: Surface,
    dpi: f32,
    mode: ImageBlendMode,
    effect: bool,
    moved: bool,
) -> Surface {
    let canvas = surface.canvas();
    canvas.clear(skia_safe::Color::TRANSPARENT);
    canvas.scale((dpi, dpi));
    let mut backend = NativeBackend::with_dpi(dpi);
    let mut frame = NativeFrameBackend {
        inner: &mut backend,
        canvas,
        texture: None,
    };
    texture(&mut frame, None, false, |be| {
        be.fill_rect(
            Rect::xywh(23.0, 25.0, 26.0, 42.0),
            Color {
                r: 0.22,
                g: 0.62,
                b: 0.76,
                a: 0.55,
            },
        );
        be.fill_rect(
            Rect::xywh(49.0, 25.0, 23.0, 42.0),
            Color {
                r: 0.47,
                g: 0.42,
                b: 0.21,
                a: 1.0,
            },
        );
        let object = Color {
            r: 0.0,
            g: 1.0,
            b: 0.0,
            a: 1.0,
        };
        if effect {
            texture(be, Some(BOUNDS), true, |be| {
                be.fill_rect(Rect::xywh(23.0, 30.0, 12.0, 15.0), object);
                stage(be, FIRST);
                be.apply_texture_filter(
                    BOUNDS,
                    TextureFilter::Shadow {
                        dx: 15.0,
                        dy: 0.0,
                        sigma: 0.0,
                        color: INK,
                        blend_mode: mode,
                    },
                );
                stage(be, if moved { LAST } else { COPY });
            });
        } else {
            let shadow = Rect::xywh(43.0, 30.0, 12.0, 15.0);
            be.push_composite_layer(shadow, 1.0, mode);
            be.fill_rect(shadow, INK);
            be.restore();
            be.fill_rect(Rect::xywh(28.0, 30.0, 12.0, 15.0), object);
        }
    });
    surface
}

fn pixel(surface: &mut Surface, scale: i32, x: i32, y: i32) -> [u8; 4] {
    let snapshot = surface.image_snapshot();
    let pixel = snapshot
        .peek_pixels()
        .unwrap()
        .get_color((x * scale, y * scale));
    [pixel.r(), pixel.g(), pixel.b(), pixel.a()]
}

#[test]
fn ordered_outer_shadow_blends_against_owned_pixels_without_leaking_parent() {
    use ImageBlendMode::*;
    for scale in [1, 2] {
        let sample = |mode, effect, moved| {
            let surface = surfaces::raster_n32_premul((240 * scale, 160 * scale)).unwrap();
            paint(surface, scale as f32, mode, effect, moved)
        };
        let mut normal = sample(Normal, true, false);
        for mode in [Normal, Multiply, Screen, Saturation, ColorBurn, LinearDodge] {
            let mut staged = sample(mode, true, false);
            let mut direct = sample(mode, false, false);
            for (x, y) in [(46, 35), (51, 35), (32, 35), (41, 35), (67, 35), (18, 59)] {
                let a = pixel(&mut staged, scale, x, y);
                let d = pixel(&mut direct, scale, x, y);
                assert!(
                    a.into_iter().zip(d).all(|(a, d)| a.abs_diff(d) <= 3),
                    "{mode:?} @{scale}x ({x},{y}): {a:?} versus {d:?}"
                );
            }
            if mode != Normal {
                assert_ne!(
                    pixel(&mut staged, scale, 51, 35),
                    pixel(&mut normal, scale, 51, 35)
                );
            }
        }
        let mut moved = sample(Multiply, true, true);
        assert_eq!(pixel(&mut moved, scale, 18, 55), [0, 0, 0, 0]);
        assert_eq!(pixel(&mut moved, scale, 20, 35), [0, 255, 0, 255]);
        assert!(pixel(&mut moved, scale, 36, 35)[3].abs_diff(211) <= 1);
    }
}
