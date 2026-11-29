//! Temporary render-to-texture passes, scoped to the painter's device.

use super::ImageBlendMode;
use crate::geometry::{Color, Rect};

#[derive(Clone, Copy, Debug)]
pub enum TextureComposite {
    Color { opacity: f32, mode: ImageBlendMode },
    Mask { luminance: bool },
}

#[derive(Clone, Copy, Debug)]
pub struct TextureLayer {
    /// Logical paint coordinates before the active painter transform. `None`
    /// uses the parent device clip. Allocation is always bounded by that clip.
    pub bounds: Option<Rect>,
    /// Snapshot the already-painted parent target before capturing. The
    /// host must never substitute a window framebuffer or unrelated surface.
    pub backdrop: bool,
    pub composite: TextureComposite,
}

#[derive(Clone, Copy, Debug)]
pub enum TextureInput {
    /// Current layer before this draw, never the draw destination itself.
    Source,
    /// The owned parent target captured when this layer began.
    Backdrop,
    /// A decoded image from the host's existing image cache.
    Image(u64),
}

#[derive(Clone, Copy, Debug)]
pub enum TextureBlend {
    Replace,
    Color(ImageBlendMode),
}

pub struct TextureShader<'a> {
    pub bounds: Rect,
    /// The shader's top-left origin is `bounds.origin`; its input coordinate
    /// unit is one document pixel, or `zoom` logical painter pixels.
    pub zoom: f32,
    pub sksl: &'a str,
    pub uniforms: &'a [(&'a str, &'a [f32])],
    /// Exactly in SkSL declaration order. Names permit native reflection to
    /// check the order used by the positional CanvasKit API.
    pub children: &'a [(&'a str, TextureInput)],
    pub opacity: f32,
    pub blend: TextureBlend,
}

#[derive(Clone, Copy, Debug)]
pub enum TextureFilter {
    Blur {
        sigma: f32,
    },
    BackdropBlur {
        sigma: f32,
    },
    Shadow {
        dx: f32,
        dy: f32,
        sigma: f32,
        color: Color,
        /// Composite the shadow with the owned parent, behind the source.
        blend_mode: ImageBlendMode,
    },
}
