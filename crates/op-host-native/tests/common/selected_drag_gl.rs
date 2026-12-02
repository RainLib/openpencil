//! Accelerated offscreen replay for the imported drag fixture. No window,
//! platform input injection, or access to a running editor is required.

use skia_safe::{gpu, AlphaType, ColorSpace, ColorType, ImageInfo, Surface};
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;

type CglObject = *mut c_void;

#[link(name = "OpenGL", kind = "framework")]
extern "C" {
    fn CGLChoosePixelFormat(attrs: *const i32, format: *mut CglObject, count: *mut i32) -> i32;
    fn CGLReleasePixelFormat(format: CglObject);
    fn CGLCreateContext(format: CglObject, share: CglObject, ctx: *mut CglObject) -> i32;
    fn CGLGetCurrentContext() -> CglObject;
    fn CGLSetCurrentContext(ctx: CglObject) -> i32;
    fn CGLReleaseContext(ctx: CglObject);
    fn glGetString(name: u32) -> *const c_char;
}

struct CurrentCgl {
    current: CglObject,
    previous: CglObject,
}

impl CurrentCgl {
    fn new() -> Self {
        const ACCELERATED: i32 = 73;
        const PROFILE: i32 = 99;
        const CORE_3_2: i32 = 0x3200;
        let attrs = [ACCELERATED, PROFILE, CORE_3_2, 0];
        // CGL receives a terminated attribute list and writes owned opaque
        // handles on success. Keep both handles on this replay thread.
        unsafe {
            let mut format = null_mut();
            let mut count = 0;
            assert_eq!(
                CGLChoosePixelFormat(attrs.as_ptr(), &mut format, &mut count),
                0
            );
            assert!(!format.is_null() && count > 0);
            let mut current = null_mut();
            let status = CGLCreateContext(format, null_mut(), &mut current);
            CGLReleasePixelFormat(format);
            assert_eq!(status, 0);
            assert!(!current.is_null());
            let ctx = Self {
                current,
                previous: CGLGetCurrentContext(),
            };
            assert_eq!(CGLSetCurrentContext(current), 0);
            let renderer = glGetString(0x1f01); // GL_RENDERER
            assert!(!renderer.is_null());
            eprintln!(
                "Replay GL renderer: {}",
                CStr::from_ptr(renderer).to_string_lossy()
            );
            ctx
        }
    }
}

impl Drop for CurrentCgl {
    fn drop(&mut self) {
        // The surface and Ganesh context are dropped before this handle.
        unsafe {
            let _ = CGLSetCurrentContext(self.previous);
            CGLReleaseContext(self.current);
        }
    }
}

pub struct GpuReplay {
    pub context: gpu::DirectContext,
    _active: CurrentCgl,
}

impl GpuReplay {
    pub fn new() -> Self {
        let active = CurrentCgl::new();
        let interface = gpu::gl::Interface::new_native().expect("native GL interface");
        let context = gpu::direct_contexts::make_gl(interface, None).expect("Ganesh GL context");
        Self {
            context,
            _active: active,
        }
    }

    pub fn make_surface(&mut self, size: (i32, i32)) -> Surface {
        let info = ImageInfo::new(
            size,
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        );
        let mut surface = gpu::surfaces::render_target(
            &mut self.context,
            gpu::Budgeted::Yes,
            &info,
            0,
            gpu::SurfaceOrigin::TopLeft,
            None,
            false,
            false,
        )
        .expect("accelerated Ganesh render target");
        assert!(surface.canvas().recording_context().is_some());
        surface
    }
}
