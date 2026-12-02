//! Offscreen Ganesh check on a real macOS OpenGL context, with no window or
//! raster fallback. Only the test reads back pixels.

use super::*;
use skia_safe::gpu;
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;

type CglObject = *mut c_void;

#[link(name = "OpenGL", kind = "framework")]
extern "C" {
    fn CGLChoosePixelFormat(attributes: *const i32, format: *mut CglObject, count: *mut i32)
        -> i32;
    fn CGLReleasePixelFormat(format: CglObject);
    fn CGLCreateContext(format: CglObject, share: CglObject, ctx: *mut CglObject) -> i32;
    fn CGLGetCurrentContext() -> CglObject;
    fn CGLSetCurrentContext(ctx: CglObject) -> i32;
    fn CGLReleaseContext(ctx: CglObject);
    fn glGetString(name: u32) -> *const c_char;
}

struct CurrentCgl {
    ctx: CglObject,
    previous: CglObject,
}

impl CurrentCgl {
    fn new() -> Self {
        const ACCELERATED: i32 = 73;
        const PROFILE: i32 = 99;
        const CORE_3_2: i32 = 0x3200;
        let attrs = [ACCELERATED, PROFILE, CORE_3_2, 0];
        // The required attribute terminator and both out parameters are live
        // for the calls. The successful calls return owned opaque handles.
        unsafe {
            let mut format = null_mut();
            let mut count = 0;
            assert_eq!(
                CGLChoosePixelFormat(attrs.as_ptr(), &mut format, &mut count),
                0
            );
            assert!(!format.is_null() && count > 0);
            let mut ctx = null_mut();
            let status = CGLCreateContext(format, null_mut(), &mut ctx);
            CGLReleasePixelFormat(format);
            assert_eq!(status, 0);
            assert!(!ctx.is_null());
            let current = Self {
                ctx,
                previous: CGLGetCurrentContext(),
            };
            assert_eq!(CGLSetCurrentContext(ctx), 0);
            let renderer = glGetString(0x1F01); // GL_RENDERER
            assert!(!renderer.is_null());
            eprintln!(
                "Pen SDF Ganesh GL renderer: {}",
                CStr::from_ptr(renderer).to_string_lossy()
            );
            current
        }
    }
}

impl Drop for CurrentCgl {
    fn drop(&mut self) {
        // Ganesh objects are dropped first. Restore the thread's previous
        // handle before releasing ours, including during an assertion unwind.
        unsafe {
            let _ = CGLSetCurrentContext(self.previous);
            CGLReleaseContext(self.ctx);
        }
    }
}

fn read_gpu(image: &Image, ctx: &mut gpu::DirectContext) -> Pixels {
    assert!(image.is_texture_backed() && image.color_type() == ColorType::RGBAF16);
    let width = image.width() as usize;
    let height = image.height() as usize;
    let mut half = vec![0_u16; width * height * 4];
    assert!(image.read_pixels_with_context(
        ctx,
        image.image_info(),
        &mut half,
        width * 8,
        (0, 0),
        CachingHint::Disallow,
    ));
    let texels: Vec<_> = half
        .chunks_exact(4)
        .map(|p| std::array::from_fn(|i| half_to_f32(p[i])))
        .collect();
    assert!(texels
        .iter()
        .all(|v| v.iter().all(|c| c.is_finite()) && v[3] == 1.0));
    Pixels { width, texels }
}

fn fill_gpu_coverage(dest: &Canvas, density: i32) -> Image {
    let mut coverage = dest
        .new_surface(
            &ImageInfo::new(
                (64 * density, 48 * density),
                ColorType::RGBA8888,
                AlphaType::Premul,
                ColorSpace::new_srgb(),
            ),
            None,
        )
        .unwrap();
    let canvas = coverage.canvas();
    canvas.clear(Color::TRANSPARENT);
    canvas.scale((density as f32, density as f32));
    let mut paint = Paint::default();
    for (bounds, alpha) in [
        (Rect::new(6.0, 8.0, 30.0, 37.0), 1.0),
        (Rect::new(41.0, 5.0, 58.0, 19.0), 0.75),
        (Rect::new(41.0, 30.0, 58.0, 43.0), 0.25),
    ] {
        paint.set_color4f(Color4f::new(1.0, 0.0, 0.0, alpha), None);
        canvas.draw_rect(bounds, &paint);
    }
    let image = coverage.image_snapshot();
    assert!(image.is_texture_backed());
    image
}

#[test]
#[ignore = "requires accelerated macOS OpenGL for a real texture-backed witness"]
fn r222_analytic_and_coverage_in_offscreen_ganesh_gl() {
    let _cgl = CurrentCgl::new();
    let interface = gpu::gl::Interface::new_native().expect("native GL interface");
    let mut ctx = gpu::direct_contexts::make_gl(interface, None).expect("Ganesh GL context");
    let info = ImageInfo::new(
        (32, 24),
        ColorType::RGBA8888,
        AlphaType::Premul,
        ColorSpace::new_srgb(),
    );
    let mut surface = gpu::surfaces::render_target(
        &mut ctx,
        gpu::Budgeted::Yes,
        &info,
        0,
        gpu::SurfaceOrigin::TopLeft,
        None,
        false,
        false,
    )
    .expect("active texture-backed surface");
    assert!(surface.canvas().recording_context().is_some());
    let mut effects = PenSdfEffects::default();
    let data = witness();
    for density in [1, 2] {
        let tile = tile(density as f32);
        let analytic = materialize(
            surface.canvas(),
            tile,
            PenSdfInput::Analytic(Geometry::Rect(PRIMARY)),
            &mut effects,
        )
        .unwrap();
        let coverage = fill_gpu_coverage(surface.canvas(), density);
        let alpha = materialize(
            surface.canvas(),
            tile,
            PenSdfInput::Coverage(&coverage),
            &mut effects,
        )
        .unwrap();
        let (ak, ck, limits) = if density == 1 {
            ("fill1x", "alpha1x", ALPHA_1X)
        } else {
            ("fill2x", "alpha2x", ALPHA_2X)
        };
        read_gpu(analytic.image(), &mut ctx).compare_witness(&data, ak, EXACT);
        read_gpu(alpha.image(), &mut ctx).compare_witness(&data, ck, limits);
        let sample = RuntimeEffect::make_for_shader("uniform shader field; half4 main(float2 p) { return field.eval(float2(p.x - 6.5, 22.5)); }", None).unwrap();
        let child = analytic.to_shader(None).unwrap();
        let output_info = ImageInfo::new(
            (14, 1),
            ColorType::RGBAF16,
            AlphaType::Premul,
            ColorSpace::new_srgb_linear(),
        );
        let mut out = surface.canvas().new_surface(&output_info, None).unwrap();
        let mut paint = Paint::default();
        paint
            .set_shader(
                sample
                    .make_shader(Data::new_copy(&[]), &[child.into()], None)
                    .unwrap(),
            )
            .set_blend_mode(BlendMode::Src);
        out.canvas().draw_paint(&paint);
        let points = read_gpu(&out.image_snapshot(), &mut ctx);
        if density == 1 {
            points.compare("raw left clamp", [0, 0], [-5.5, 1.0, 0.0, 1.0], EXACT);
            points.compare("raw zero crossing", [12, 0], [0.0, 1.0, 0.0, 1.0], EXACT);
        }
    }
    let cpu_only = mask(1, [1.0, 0.0, 0.0], Mask::Empty);
    assert_eq!(
        materialize(
            surface.canvas(),
            tile(1.0),
            PenSdfInput::Coverage(&cpu_only),
            &mut effects
        )
        .unwrap_err(),
        PenSdfError::IncompatibleCoverage
    );
}

#[test]
#[ignore = "requires accelerated macOS OpenGL for a real texture-backed witness"]
fn pen_fill_plan_coverage_is_texture_backed_in_offscreen_ganesh_gl() {
    let _cgl = CurrentCgl::new();
    let interface = gpu::gl::Interface::new_native().expect("native GL interface");
    let mut ctx = gpu::direct_contexts::make_gl(interface, None).expect("Ganesh GL context");
    let info = ImageInfo::new_n32_premul((32, 24), ColorSpace::new_srgb());
    let mut surface = gpu::surfaces::render_target(
        &mut ctx,
        gpu::Budgeted::Yes,
        &info,
        0,
        gpu::SurfaceOrigin::TopLeft,
        None,
        false,
        false,
    )
    .expect("active texture-backed surface");
    let canvas = surface.canvas();
    canvas.scale((3.0, 0.5));
    canvas.clip_rect(Rect::from_xywh(1.0, 1.0, 2.0, 2.0), None, Some(false));
    let matrix = canvas.local_to_device_as_3x3();
    let clip = canvas.device_clip_bounds();
    let node = authored_fill_node();
    let mut inner = NativeBackend::with_dpi(1.25);
    let mut frame = NativeFrameBackend::new(&mut inner, canvas);
    let mut effects = PenSdfEffects::default();
    for dpr in [1.0, 2.0] {
        let plan = FillSdfPlan::for_vector(&node, dpr).unwrap();
        let field = frame.materialize_pen_fill(&plan, &mut effects).unwrap();
        assert_authored_ring_field(&plan, &read_gpu(field.image(), &mut ctx));
    }
    assert_eq!(canvas.local_to_device_as_3x3(), matrix);
    assert_eq!(canvas.device_clip_bounds(), clip);
}

#[test]
#[ignore = "requires accelerated macOS OpenGL for the actual generated Fill draw"]
fn native_generated_fill_port_paints_the_editor_ring_in_offscreen_ganesh_gl() {
    use crate::backend::{
        frame_generated_fill::tests::{
            assert_ring_pixels, paint_ring_scene, ring_points, FRAME_SIZE,
        },
        NativeFrameResources,
    };
    let _cgl = CurrentCgl::new();
    let interface = gpu::gl::Interface::new_native().expect("native GL interface");
    let mut ctx = gpu::direct_contexts::make_gl(interface, None).expect("Ganesh GL context");
    let info = ImageInfo::new(FRAME_SIZE, ColorType::RGBA8888, AlphaType::Premul, None);
    let mut surface = gpu::surfaces::render_target(
        &mut ctx,
        gpu::Budgeted::Yes,
        &info,
        0,
        gpu::SurfaceOrigin::TopLeft,
        None,
        false,
        false,
    )
    .expect("active texture-backed surface");
    let resources = NativeFrameResources::new(NativeBackend::with_dpi(2.0));
    paint_ring_scene(&mut surface, &resources, true);
    let result = surface.image_snapshot();
    assert!(result.is_texture_backed());
    let stride = FRAME_SIZE.0 as usize * 4;
    let mut rgba = vec![0_u8; stride * FRAME_SIZE.1 as usize];
    assert!(result.read_pixels_with_context(
        &mut ctx,
        &info,
        &mut rgba,
        stride,
        (0, 0),
        CachingHint::Disallow,
    ));
    assert_ring_pixels(ring_points().map(|(x, y)| {
        let i = y as usize * stride + x as usize * 4;
        Color::from_argb(rgba[i + 3], rgba[i], rgba[i + 1], rgba[i + 2])
    }));
}

#[test]
#[ignore = "requires accelerated macOS OpenGL for the shared Pen Effect scene"]
fn native_pen_effect_shared_scene_in_offscreen_ganesh_gl() {
    use crate::backend::frame_pen_effect::tests::{
        assert_fixture, paint_fixture, probes, resources, SIZE,
    };
    let _cgl = CurrentCgl::new();
    let interface = gpu::gl::Interface::new_native().expect("native GL interface");
    let mut ctx = gpu::direct_contexts::make_gl(interface, None).expect("Ganesh GL context");
    let info = ImageInfo::new(SIZE, ColorType::RGBA8888, AlphaType::Premul, None);
    let render = |ctx: &mut gpu::DirectContext, bitmap, scoped| {
        let mut surface = gpu::surfaces::render_target(
            ctx,
            gpu::Budgeted::Yes,
            &info,
            0,
            gpu::SurfaceOrigin::TopLeft,
            None,
            false,
            false,
        )
        .expect("active texture-backed surface");
        paint_fixture(&mut surface, &resources(bitmap), scoped, true);
        let result = surface.image_snapshot();
        assert!(result.is_texture_backed());
        let stride = SIZE.0 as usize * 4;
        let mut rgba = vec![0_u8; stride * SIZE.1 as usize];
        assert!(result.read_pixels_with_context(
            ctx,
            &info,
            &mut rgba,
            stride,
            (0, 0),
            CachingHint::Disallow,
        ));
        rgba
    };
    let pixels = render(&mut ctx, true, true);
    assert_fixture(
        probes().map(|(x, y)| {
            let i = (y as usize * SIZE.0 as usize + x as usize) * 4;
            Color::from_argb(pixels[i + 3], pixels[i], pixels[i + 1], pixels[i + 2])
        }),
        true,
    );
    assert_eq!(
        render(&mut ctx, false, true),
        render(&mut ctx, false, false)
    );
}
