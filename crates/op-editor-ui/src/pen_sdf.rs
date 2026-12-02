//! Backend-neutral Pen SDF field producers for the existing texture pipeline.
//!
//! A field is opaque RGBA_F16 data: signed logical distance, X-right and
//! Y-up derivatives per texel, and alpha 1. Use true (not normalized) F16,
//! identical working color space for every pass, and Src blending. Run with
//! an identity canvas matrix at texel centers, then bind the final field
//! using the caller's crop transform. The final field uses linear/clamp
//! sampling and the intermediate F16 children use nearest/clamp.
//!
//! The caller chooses analytic geometry for an unclipped vector fill, or
//! provides alpha from a geometry mask or a pre-effect subtree capture.
//! No canvas/DOM/device state is read here. See the R224 fixture readme for
//! the pass sequence and CanvasKit/Skia integration contract.

#[path = "pen_sdf/cpu.rs"]
mod cpu;
pub use cpu::alpha_field;
#[path = "pen_sdf/binding.rs"]
mod binding;
pub use binding::{ContentCapture, FieldBinding, FragmentDomain, ScaleTranslate};

/// The longest side of the generated field, not of the incoming content capture.
pub const MAX_FIELD_EDGE: u32 = 1024;
const MAX_F16: f32 = 65_504.0;

/// Node-local rect in a Y-down basis. It is independent of device clipping,
/// node placement and the fragment's `@resolution` basis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalRect {
    pub origin: [f32; 2],
    pub size: [f32; 2],
}

impl LocalRect {
    fn valid(self) -> bool {
        self.origin.into_iter().all(f32::is_finite)
            && self.size.into_iter().all(|x| x.is_finite() && x > 0.0)
    }
}

/// Dimensions and scales shared by the two producers. The alpha distance
/// gain uses the uniform capped density before ceil. Analytic sampling uses
/// the exact per-axis pitch after ceil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldTile {
    crop: LocalRect,
    pixels: [u32; 2],
    density: f32,
}

impl FieldTile {
    /// Request pixels per local unit, e.g. DPR for a vector fill or source
    /// width / visual width for an effect. Reject nonfinite inputs and
    /// distances outside the safe range of an F16 target.
    pub fn new(crop: LocalRect, requested_density: f32) -> Option<Self> {
        if !crop.valid() || !requested_density.is_finite() || requested_density <= 0.0 {
            return None;
        }
        let max_side = crop.size[0].max(crop.size[1]);
        let density = requested_density.min(MAX_FIELD_EDGE as f32 / max_side);
        let pixels = crop
            .size
            .map(|x| ((x * density).ceil() as u32).clamp(1, MAX_FIELD_EDGE));
        let tile = Self {
            crop,
            pixels,
            density,
        };
        (tile.distance_uniforms()[1] <= MAX_F16).then_some(tile)
    }

    pub fn crop(self) -> LocalRect {
        self.crop
    }

    pub fn pixels(self) -> [u32; 2] {
        self.pixels
    }

    pub fn density(self) -> f32 {
        self.density
    }

    pub fn local_per_texel(self) -> [f32; 2] {
        [
            self.crop.size[0] / self.pixels[0] as f32,
            self.crop.size[1] / self.pixels[1] as f32,
        ]
    }

    /// Seed pass uniforms, in declaration order.
    pub fn seed_uniforms(self) -> [f32; 2] {
        self.pixels.map(|n| n as f32)
    }

    /// Distance pass uniforms. In the absence of a seed, use a finite
    /// tile-diagonal distance of the appropriate sign.
    pub fn distance_uniforms(self) -> [f32; 2] {
        let [w, h] = self.seed_uniforms();
        let gain = self.density.recip();
        [gain, w.hypot(h) * gain]
    }

    /// Render one jump pass for each step, in this order.
    pub fn jump_steps(self) -> impl Iterator<Item = u32> {
        let edge = self.pixels[0].max(self.pixels[1]);
        (0..=edge.ilog2()).rev().map(|shift| 1 << shift)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Geometry {
    Rect(LocalRect),
    /// One circular radius shared by all corners.
    RoundRect {
        bounds: LocalRect,
        radius: f32,
    },
    Oval(LocalRect),
}

impl Geometry {
    /// Only call for truly analytic, unclipped fill geometry. Return None
    /// for nonrepresentable shapes so the caller can use its mask route.
    pub fn prepare(self, tile: FieldTile) -> Option<AnalyticField> {
        let (bounds, radius, oval) = match self {
            Self::Rect(bounds) => (bounds, 0.0, false),
            Self::RoundRect { bounds, radius } => (bounds, radius, false),
            Self::Oval(bounds) => (bounds, 0.0, true),
        };
        if !bounds.valid() {
            return None;
        }
        let half_size = bounds.size.map(|x| x * 0.5);
        let min_half = half_size[0].min(half_size[1]);
        let max_half = half_size[0].max(half_size[1]);
        if min_half <= 0.0 || !radius.is_finite() || radius < 0.0 || radius > min_half {
            return None;
        }
        let crop = tile.crop;
        let center = std::array::from_fn(|i| bounds.origin[i] - crop.origin[i] + half_size[i]);
        let far: [f32; 2] = std::array::from_fn(|i| {
            center[i].abs().max((crop.size[i] - center[i]).abs()) + half_size[i]
        });
        // Keep the ellipse root well-conditioned and both producers inside
        // the representable distance range. Very thin ovals use alpha.
        if !center.into_iter().all(f32::is_finite)
            || far[0].hypot(far[1]) > MAX_F16
            || (oval && (max_half / min_half > 1024.0 || far[0].max(far[1]) / min_half > 1.0e8))
        {
            return None;
        }
        Some(AnalyticField {
            tile,
            center,
            half_size,
            radius,
            oval,
        })
    }
}

/// Prepared geometry descriptor, ready for the analytic RuntimeEffect or
/// for evaluating independent raster checks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnalyticField {
    tile: FieldTile,
    center: [f32; 2],
    half_size: [f32; 2],
    radius: f32,
    oval: bool,
}

impl AnalyticField {
    /// Analytic pass uniforms, in declaration order.
    pub fn uniforms(self) -> [f32; 8] {
        let [dx, dy] = self.center;
        let [hx, hy] = self.half_size;
        let [sx, sy] = self.tile.local_per_texel();
        [
            dx,
            dy,
            hx,
            hy,
            sx,
            sy,
            self.radius,
            if self.oval { 1.0 } else { 0.0 },
        ]
    }

    /// CPU reference at one top-left-origin texel index.
    pub fn sample(self, x: u32, y: u32) -> Option<[f32; 4]> {
        cpu::analytic_sample(self, x, y)
    }
}

/// RuntimeEffect source and positional binding contract. Uniforms are
/// contiguous f32 scalars/vectors as named in each source. Bind children
/// in the order listed, not by the receiving shader's authored inputs.
#[derive(Clone, Copy)]
pub struct Kernel {
    pub source: &'static str,
    pub uniforms: &'static [(&'static str, usize)],
    pub children: &'static [&'static str],
}

impl Kernel {
    pub fn uniform_floats(self) -> usize {
        self.uniforms.iter().map(|&(_, count)| count).sum()
    }

    /// Adapt the packed scalars to the existing named Skia uniform binder.
    /// CanvasKit can use the same packed scalars directly.
    pub fn named_uniforms(
        self,
        mut flat: &[f32],
    ) -> Option<impl Iterator<Item = (&'static str, &[f32])>> {
        (flat.len() == self.uniform_floats()).then(|| {
            self.uniforms.iter().map(move |&(name, count)| {
                let (value, rest) = flat.split_at(count);
                flat = rest;
                (name, value)
            })
        })
    }
}

pub const ANALYTIC: Kernel = Kernel {
    source: include_str!("pen_sdf/analytic.sksl"),
    uniforms: &[
        ("centerFromCrop", 2),
        ("halfSize", 2),
        ("localPerTexel", 2),
        ("radius", 1),
        ("oval", 1),
    ],
    children: &[],
};
pub const SEED: Kernel = Kernel {
    source: concat!(
        include_str!("pen_sdf/coordinates.sksl"),
        include_str!("pen_sdf/seed.sksl")
    ),
    uniforms: &[("fieldSize", 2)],
    children: &["coverage"],
};
pub const JUMP: Kernel = Kernel {
    source: concat!(
        include_str!("pen_sdf/coordinates.sksl"),
        include_str!("pen_sdf/jump.sksl")
    ),
    uniforms: &[("jump", 1)],
    children: &["seeds"],
};
pub const DISTANCE: Kernel = Kernel {
    source: concat!(
        include_str!("pen_sdf/coordinates.sksl"),
        include_str!("pen_sdf/distance.sksl")
    ),
    uniforms: &[("unitsPerSeedTexel", 1), ("missingDistance", 1)],
    children: &["seeds", "coverage"],
};
pub const GAUSSIAN: Kernel = Kernel {
    source: include_str!("pen_sdf/gaussian.sksl"),
    uniforms: &[("axis", 2)],
    children: &["distanceLayer"],
};
pub const GAUSSIAN_AXES: [[f32; 2]; 2] = [[1.0, 0.0], [0.0, 1.0]];
pub const SCHARR: Kernel = Kernel {
    source: include_str!("pen_sdf/scharr.sksl"),
    uniforms: &[],
    children: &["distanceLayer"],
};

#[cfg(test)]
#[path = "pen_sdf/tests.rs"]
mod tests;
