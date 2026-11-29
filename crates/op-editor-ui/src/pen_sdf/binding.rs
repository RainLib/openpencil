//! Coordinate contract between a Pen fragment, its visual crop and the
//! two render-to-texture passes. Inputs are already node-local, Y-down.

use super::{FieldTile, LocalRect};

const MAX_CAPTURE_EDGE: u32 = 2048;

/// Unpadded node dimensions and full visual bounds expressed in the same
/// basis. The logical origin is [0, 0]; the visual origin may be negative.
/// Neither rectangle depends on the current viewport clip or world matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FragmentDomain {
    size: [f32; 2],
    visual: LocalRect,
}

impl FragmentDomain {
    pub fn new(size: [f32; 2], visual: LocalRect) -> Option<Self> {
        let valid = LocalRect {
            origin: [0.0; 2],
            size,
        }
        .valid()
            && visual.valid()
            && (0..2).all(|axis| (visual.origin[axis] + visual.size[axis]).is_finite());
        valid.then_some(Self { size, visual })
    }

    pub fn resolution(self) -> [f32; 2] {
        self.size
    }

    /// Draw the fragment over this rect, retaining the logical origin and
    /// resolution. The compositor applies the real node transform later.
    pub fn output(self) -> LocalRect {
        self.visual
    }

    /// For an unclipped analytic shape or a geometry-only coverage mask.
    /// This density is the camera DPR, not the current render pass zoom.
    pub fn geometry_field(self, camera_dpr: f32) -> Option<FieldBinding> {
        self.field_at_density(camera_dpr)
    }

    /// Prepare the pre-effect subtree capture. The painter uses the full
    /// visual bounds, not a cropped snapshot of the active device.
    pub fn effect_capture(self, render_density: f32) -> Option<ContentCapture> {
        let requested = f64::from(render_density);
        if !requested.is_finite() || requested <= 0.0 {
            return None;
        }
        let longest = f64::from(self.visual.size[0].max(self.visual.size[1]));
        let density = requested.min(f64::from(MAX_CAPTURE_EDGE) / longest);
        let pixels = self
            .visual
            .size
            .map(|length| ((f64::from(length) * density).ceil() as u32).clamp(1, MAX_CAPTURE_EDGE));
        Some(ContentCapture {
            domain: self,
            density,
            pixels,
        })
    }

    fn field_at_density(self, density: f32) -> Option<FieldBinding> {
        let tile = FieldTile::new(self.visual, density)?;
        Some(FieldBinding {
            tile,
            virtual_extent: self.virtual_extent(tile.pixels())?,
        })
    }

    fn virtual_extent(self, pixels: [u32; 2]) -> Option<[u32; 2]> {
        let mut virtual_extent = [0; 2];
        for (axis, extent) in virtual_extent.iter_mut().enumerate() {
            let texels = f64::from(pixels[axis]);
            let logical_to_visual = f64::from(self.size[axis]) / f64::from(self.visual.size[axis]);
            let rounded = (texels * logical_to_visual).round();
            // The R229 adapter carries this as a finite, exact float before
            // lowering it to an ivec2. Do not overflow or round it again.
            if rounded > f64::from(1 << 24) {
                return None;
            }
            *extent = rounded as u32;
        }
        Some(virtual_extent)
    }
}

/// Per-axis scale plus translation. Points are [x, y] in a Y-down basis;
/// the two axes are deliberately not swapped or flipped here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleTranslate {
    pub scale: [f32; 2],
    pub translate: [f32; 2],
}

/// Detached content pixels, at a separately bounded render density. The
/// density sets the capture canvas matrix; ceil may leave a fractional
/// pixel at the right/bottom. Do not fill that margin by stretching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContentCapture {
    domain: FragmentDomain,
    density: f64,
    pixels: [u32; 2],
}

impl ContentCapture {
    pub fn domain(self) -> FragmentDomain {
        self.domain
    }

    pub fn pixels(self) -> [u32; 2] {
        self.pixels
    }

    /// The pre-effect Object uses the whole crop and its realized tile
    /// size, not the current device clip or the requesting shader's L.
    /// This sampling map is separate from the uniform rasterization map.
    pub fn image_to_fragment(self) -> ScaleTranslate {
        ScaleTranslate {
            scale: std::array::from_fn(|axis| {
                self.domain.visual.size[axis] / self.pixels[axis] as f32
            }),
            translate: self.domain.visual.origin,
        }
    }

    pub fn virtual_extent(self) -> Option<[u32; 2]> {
        self.domain.virtual_extent(self.pixels)
    }

    /// Translate a fragment's untransformed logical origin in painter
    /// coordinates to the full node-local capture. The caller starts on an
    /// identity offscreen, without copying the parent CTM or scissor.
    pub fn painter_to_capture(self, logical_origin: [f32; 2], zoom: f32) -> Option<ScaleTranslate> {
        if !zoom.is_finite() || zoom <= 0.0 || !logical_origin.iter().all(|x| x.is_finite()) {
            return None;
        }
        let scale = self.density / f64::from(zoom);
        let translate = std::array::from_fn(|axis| {
            (-f64::from(logical_origin[axis]) * scale
                - f64::from(self.domain.visual.origin[axis]) * self.density) as f32
        });
        let scale = scale as f32;
        (scale.is_finite() && scale > 0.0 && translate.iter().all(|x| x.is_finite())).then_some(
            ScaleTranslate {
                scale: [scale; 2],
                translate,
            },
        )
    }

    /// Pen bases the alpha field on the realized capture width divided
    /// by visual width, not on the requested scale before rounding.
    pub fn field(self) -> Option<FieldBinding> {
        let density = self.pixels[0] as f32 / self.domain.visual.size[0];
        self.domain.field_at_density(density)
    }
}

/// A single generated resource plus the virtual sampler dimensions that
/// its consumer exposes through the existing `textureSize` seam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldBinding {
    tile: FieldTile,
    virtual_extent: [u32; 2],
}

impl FieldBinding {
    pub fn tile(self) -> FieldTile {
        self.tile
    }

    /// Image pixels to the receiving shader's unflipped local coordinates.
    /// The GLSL adapter already accounts for the Y-up GLSL sampler basis.
    pub fn image_to_fragment(self) -> ScaleTranslate {
        ScaleTranslate {
            scale: self.tile.local_per_texel(),
            translate: self.tile.crop().origin,
        }
    }

    pub fn virtual_extent(self) -> [u32; 2] {
        self.virtual_extent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crop(origin: [f32; 2], size: [f32; 2]) -> LocalRect {
        LocalRect { origin, size }
    }

    #[test]
    fn effect_keeps_the_r222_offset_virtual_size_and_draw_bounds() {
        let visual = crop([-11.0, -7.0], [80.0, 60.0]);
        let domain = FragmentDomain::new([64.0, 48.0], visual).unwrap();
        let capture = domain.effect_capture(2.0).unwrap();
        let field = capture.field().unwrap();
        assert_eq!(domain.resolution(), [64.0, 48.0]);
        assert_eq!(domain.output(), visual);
        assert_eq!(capture.pixels(), [160, 120]);
        assert_eq!(field.tile().pixels(), [160, 120]);
        assert_eq!(field.virtual_extent(), [128, 96]);
        assert_eq!(
            field.image_to_fragment(),
            ScaleTranslate {
                scale: [0.5, 0.5],
                translate: [-11.0, -7.0],
            }
        );
        assert_eq!(
            capture.painter_to_capture([92.0, 144.0], 4.0).unwrap(),
            ScaleTranslate {
                scale: [0.5, 0.5],
                translate: [-24.0, -58.0],
            }
        );
    }

    #[test]
    fn capture_and_field_have_independent_caps_and_never_clip_the_visual_crop() {
        let visual = crop([-13.0, 4.0], [2048.0, 34.0]);
        let domain = FragmentDomain::new([1600.0, 22.0], visual).unwrap();
        let capture = domain.effect_capture(4.0).unwrap();
        let field = capture.field().unwrap();
        assert_eq!(capture.pixels(), [2048, 34]);
        assert_eq!(field.tile().pixels(), [1024, 17]);
        assert_eq!(field.tile().crop(), visual);
        assert_eq!(field.virtual_extent(), [800, 11]);
        assert_eq!(field.image_to_fragment().scale, [2.0; 2]);
    }

    #[test]
    fn fractional_effect_capture_uses_realized_width_and_its_original_uniform_map() {
        let visual = crop([0.0; 2], [17.25, 16.5]);
        let domain = FragmentDomain::new(visual.size, visual).unwrap();
        let capture = domain.effect_capture(1.5).unwrap();
        let field = capture.field().unwrap();
        assert_eq!(capture.pixels(), [26, 25]);
        assert_eq!(
            capture.painter_to_capture([0.0; 2], 1.0).unwrap().scale,
            [1.5; 2]
        );
        assert_eq!(field.tile().density(), 26.0 / 17.25);
        assert_eq!(domain.geometry_field(1.0).unwrap().tile().density(), 1.0);
    }

    #[test]
    fn invalid_domains_and_capture_transforms_fail_without_a_texture() {
        assert!(FragmentDomain::new([0.0, 90.0], crop([0.0; 2], [1.0; 2])).is_none());
        assert!(FragmentDomain::new([90.0; 2], crop([f32::NAN, 0.0], [1.0; 2])).is_none());
        let d = FragmentDomain::new([64.0; 2], crop([0.0; 2], [64.0; 2])).unwrap();
        assert!(d.effect_capture(f32::INFINITY).is_none());
        assert!(d.geometry_field(-0.5).is_none());
        assert!(d
            .effect_capture(1.0)
            .unwrap()
            .painter_to_capture([0.0; 2], 0.0)
            .is_none());
    }
}
