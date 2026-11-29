//! Materialize a native Pen distance field on the active Skia renderer.
//!
//! The caller owns full-crop coverage, the logical shader basis and image
//! caching by geometry or capture generation. This module never reads the
//! parent pixels, substitutes another mask, or draws to the active canvas.

use super::NativeFrameBackend;
use op_editor_ui::pen_sdf::{
    self, ContentCapture, FieldBinding, FieldTile, Geometry, Kernel, ScaleTranslate,
};
use op_editor_ui::widgets::pen_sdf_fill::FillSdfPlan;
use skia_safe::runtime_effect::{uniform::Type, ChildPtr, ChildType};
use skia_safe::{
    AlphaType, BlendMode, Canvas, Color, ColorType, Data, FilterMode, IRect, Image, ImageInfo,
    Matrix, MipmapMode, Paint, RuntimeEffect, SamplingOptions, Shader, Surface, TileMode,
};
use std::mem::{size_of, size_of_val};

/// The coverage image, if used, must contain actual alpha for the whole
/// `FieldTile::crop()`. Image edges map to crop edges, not to a device clip.
pub enum PenSdfInput<'a> {
    /// An unclipped rect, uniform circular round rect, or oval. The
    /// materializer validates it for this tile using `Geometry::prepare`.
    Analytic(Geometry),
    /// A realized image of vector coverage or of the pre-effect subtree.
    /// For Ganesh it must be texture-backed in the active canvas's context.
    /// For raster it must be raster-backed. Use an alpha-bearing format,
    /// even when the actual coverage samples happen to be all ones.
    Coverage(&'a Image),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PenSdfError {
    #[error("geometry cannot be represented by the analytic Pen SDF for this tile")]
    InvalidGeometry,
    #[error("the Pen SDF requires a nonempty coverage image with real alpha")]
    InvalidCoverage,
    #[error("the coverage image does not belong to the active Skia renderer")]
    IncompatibleCoverage,
    #[error("the active Skia renderer cannot allocate a compatible RGBA_F16 tile")]
    IncompatibleSurface,
    #[error("the active Skia renderer cannot capture the full local Pen effect input")]
    ContentCapture,
    #[error("Pen SDF SkSL compilation failed at {stage}: {message}")]
    Compile {
        stage: &'static str,
        message: String,
    },
    #[error("unexpected Pen SDF shader bindings at {0}")]
    Bindings(&'static str),
    #[error("Skia could not create the Pen SDF shader at {0}")]
    Shader(&'static str),
    #[error("Skia did not return a compatible RGBA_F16 snapshot at {0}")]
    Snapshot(&'static str),
}

/// Owned field pixels and their exact crop. On Ganesh, cache the image only
/// for the lifetime of the context that created it.
#[derive(Clone, Debug)]
pub struct PenSdfField {
    image: Image,
    tile: FieldTile,
}

impl PenSdfField {
    pub fn image(&self) -> &Image {
        &self.image
    }

    pub fn into_image(self) -> Image {
        self.image
    }

    pub fn tile(&self) -> FieldTile {
        self.tile
    }

    /// Bind it as signed data, not as a color texture. The optional Skia
    /// local matrix maps image coordinates into the receiving shader's
    /// coordinate space. With no matrix, sample in top-left field texels.
    /// The caller owns the crop transform and the one GLSL Y conversion.
    pub fn to_shader(&self, image_to_child: Option<&Matrix>) -> Result<Shader, PenSdfError> {
        if image_to_child.is_some_and(|matrix| !matrix.is_finite() || matrix.invert().is_none()) {
            return Err(PenSdfError::Bindings("field child transform"));
        }
        raw_child(
            &self.image,
            FilterMode::Linear,
            MipmapMode::None,
            image_to_child,
        )
        .ok_or(PenSdfError::Shader("field child"))
    }

    /// Use the compiled fill/effect's logical fragment basis, not the
    /// current canvas clip or the size of its compositing target.
    pub fn to_fragment_shader(&self, binding: FieldBinding) -> Result<Shader, PenSdfError> {
        if binding.tile() != self.tile {
            return Err(PenSdfError::Bindings("field child tile"));
        }
        let placement = binding.image_to_fragment();
        self.to_shader(Some(&Matrix::scale_translate(
            (placement.scale[0], placement.scale[1]),
            (placement.translate[0], placement.translate[1]),
        )))
    }
}

/// Capture real pre-effect paint on a detached, compatible target. The
/// caller replays the intended subtree up to its shader cut, through this
/// canvas rather than the outer compositing canvas. No root opacity,
/// inherited scissor, world matrix, or parent pixels are copied here.
pub fn capture_content(
    active: &Canvas,
    plan: ContentCapture,
    logical_origin: [f32; 2],
    zoom: f32,
    paint: impl FnOnce(&Canvas),
) -> Result<Image, PenSdfError> {
    let map = plan
        .painter_to_capture(logical_origin, zoom)
        .ok_or(PenSdfError::ContentCapture)?;
    capture_mapped(active, plan.pixels(), map, paint)
}

fn capture_mapped(
    active: &Canvas,
    pixels: [u32; 2],
    map: ScaleTranslate,
    paint: impl FnOnce(&Canvas),
) -> Result<Image, PenSdfError> {
    let [w, h] = pixels.map(|n| n as i32);
    let info = ImageInfo::new(
        (w, h),
        ColorType::RGBA8888,
        AlphaType::Premul,
        active.image_info().color_space(),
    );
    let mut target = active
        .new_surface(&info, None)
        .filter(|surface| surface.image_info() == info)
        .ok_or(PenSdfError::ContentCapture)?;
    let capture = target.canvas();
    capture.clear(Color::TRANSPARENT);
    capture.set_matrix(
        &Matrix::scale_translate(
            (map.scale[0], map.scale[1]),
            (map.translate[0], map.translate[1]),
        )
        .into(),
    );
    paint(capture);
    target
        .image_snapshot_with_bounds(IRect::from_size(info.dimensions()))
        .filter(|image| image.image_info() == &info)
        .ok_or(PenSdfError::ContentCapture)
}

impl NativeFrameBackend<'_> {
    /// Materialize the field for one vector or glyph fill from its own
    /// analytic geometry or a detached replay of the real AA painter.
    /// Never sample already painted color, an ancestor clip or the camera
    /// transform. The calling compositor still owns the output clip.
    pub fn materialize_pen_fill(
        &mut self,
        plan: &FillSdfPlan<'_>,
        effects: &mut PenSdfEffects,
    ) -> Result<PenSdfField, PenSdfError> {
        let tile = plan.binding().tile();
        if let Some((geometry, _)) = plan.analytic() {
            return materialize(self.canvas, tile, PenSdfInput::Analytic(geometry), effects);
        }
        let alpha = capture_mapped(
            self.canvas,
            tile.pixels(),
            plan.coverage_to_pixels(),
            |canvas| {
                let mut renderer = self.be.rw();
                let mut coverage = NativeFrameBackend::new(&mut renderer, canvas);
                plan.paint_coverage(&mut coverage);
            },
        )?;
        materialize(self.canvas, tile, PenSdfInput::Coverage(&alpha), effects)
    }
}

#[derive(Clone, Copy)]
#[repr(usize)]
enum Pass {
    Analytic,
    Seed,
    Jump,
    Distance,
    Gaussian,
    Scharr,
}

impl Pass {
    fn kernel(self) -> Kernel {
        match self {
            Self::Analytic => pen_sdf::ANALYTIC,
            Self::Seed => pen_sdf::SEED,
            Self::Jump => pen_sdf::JUMP,
            Self::Distance => pen_sdf::DISTANCE,
            Self::Gaussian => pen_sdf::GAUSSIAN,
            Self::Scharr => pen_sdf::SCHARR,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Analytic => "analytic",
            Self::Seed => "seed",
            Self::Jump => "jump",
            Self::Distance => "distance",
            Self::Gaussian => "gaussian",
            Self::Scharr => "scharr",
        }
    }
}

/// Six fixed slots, one per trusted R224 kernel. Compilation errors are
/// cached too. Reuse one instance across materializations on the render
/// thread. The cache stores no tiles, surfaces, or authored shaders.
#[derive(Default)]
pub struct PenSdfEffects {
    effects: [Option<Result<RuntimeEffect, PenSdfError>>; Pass::Scharr as usize + 1],
}

impl PenSdfEffects {
    fn program(&mut self, pass: Pass) -> Result<&RuntimeEffect, PenSdfError> {
        self.effects[pass as usize]
            .get_or_insert_with(|| {
                let kernel = pass.kernel();
                let effect =
                    RuntimeEffect::make_for_shader(kernel.source, None).map_err(|message| {
                        PenSdfError::Compile {
                            stage: pass.name(),
                            message,
                        }
                    })?;
                if !matches_layout(&effect, kernel) {
                    return Err(PenSdfError::Bindings(pass.name()));
                }
                Ok(effect)
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn shader(
        &mut self,
        pass: Pass,
        uniforms: &[f32],
        children: &[ChildPtr],
    ) -> Result<Shader, PenSdfError> {
        let kernel = pass.kernel();
        if uniforms.len() != kernel.uniform_floats()
            || uniforms.len() > 8
            || uniforms.iter().any(|value| !value.is_finite())
            || children.len() != kernel.children.len()
        {
            return Err(PenSdfError::Bindings(pass.name()));
        }
        let mut bytes = [0; 8 * size_of::<f32>()];
        for (slot, value) in bytes.chunks_exact_mut(size_of::<f32>()).zip(uniforms) {
            slot.copy_from_slice(&value.to_ne_bytes());
        }
        let uniforms = Data::new_copy(&bytes[..size_of_val(uniforms)]);
        self.program(pass)?
            .make_shader(uniforms, children, None)
            .ok_or(PenSdfError::Shader(pass.name()))
    }
}

fn matches_layout(effect: &RuntimeEffect, kernel: Kernel) -> bool {
    if effect.uniform_size() != kernel.uniform_floats() * size_of::<f32>()
        || effect.uniforms().len() != kernel.uniforms.len()
        || effect.children().len() != kernel.children.len()
    {
        return false;
    }
    let mut offset = 0;
    for (uniform, &(name, count)) in effect.uniforms().iter().zip(kernel.uniforms) {
        let bytes = count * size_of::<f32>();
        if uniform.name() != name
            || uniform.offset() != offset
            || uniform.is_color()
            || uniform.is_array()
            || uniform.size_in_bytes() != bytes
            || !matches!((count, uniform.ty()), (1, Type::Float) | (2, Type::Float2))
        {
            return false;
        }
        offset += bytes;
    }
    effect
        .children()
        .iter()
        .zip(kernel.children)
        .enumerate()
        .all(|(index, (child, name))| {
            child.index() == index && child.name() == *name && child.ty() == ChildType::Shader
        })
}

/// Make a reusable signed F16 image. Scratch and final stores use the
/// active canvas's color-space metadata with numeric alpha 1. Raw children
/// bypass the color transfer and premultiplication rules of image shaders.
pub fn materialize(
    canvas: &Canvas,
    tile: FieldTile,
    input: PenSdfInput<'_>,
    effects: &mut PenSdfEffects,
) -> Result<PenSdfField, PenSdfError> {
    let mut targets = FieldTargets::new(canvas, tile)?;
    let image = match input {
        PenSdfInput::Analytic(geometry) => {
            let analytic = geometry.prepare(tile).ok_or(PenSdfError::InvalidGeometry)?;
            let mut output = targets.allocate(canvas)?;
            let shader = effects.shader(Pass::Analytic, &analytic.uniforms(), &[])?;
            targets.draw(&mut output, shader, Pass::Analytic)?
        }
        PenSdfInput::Coverage(coverage) => {
            alpha_field(canvas, &mut targets, tile, coverage, effects)?
        }
    };
    Ok(PenSdfField { image, tile })
}

struct FieldTargets {
    info: ImageInfo,
    #[cfg(feature = "gl-host")]
    context: Option<skia_safe::gpu::RecordingContext>,
}

impl FieldTargets {
    fn new(canvas: &Canvas, tile: FieldTile) -> Result<Self, PenSdfError> {
        let active = canvas.image_info();
        if active.color_type() == ColorType::Unknown {
            return Err(PenSdfError::IncompatibleSurface);
        }
        // FieldTile caps both axes at 1024 and checks the F16 distance range.
        let [width, height] = tile.pixels().map(|n| n as i32);
        let info = ImageInfo::new(
            (width, height),
            ColorType::RGBAF16,
            AlphaType::Premul,
            active.color_space(),
        );
        #[cfg(feature = "gl-host")]
        let mut context = canvas.recording_context();
        #[cfg(feature = "gl-host")]
        if context.as_mut().is_some_and(|context| {
            context.abandoned() || !context.color_type_supported_as_surface(ColorType::RGBAF16)
        }) {
            return Err(PenSdfError::IncompatibleSurface);
        }
        Ok(Self {
            info,
            #[cfg(feature = "gl-host")]
            context,
        })
    }

    fn allocate(&self, canvas: &Canvas) -> Result<Surface, PenSdfError> {
        // Canvas::new_surface uses the active device, not a CPU fallback.
        canvas
            .new_surface(&self.info, None)
            .filter(|surface| surface.image_info() == self.info)
            .ok_or(PenSdfError::IncompatibleSurface)
    }

    fn matches_image(&mut self, image: &Image) -> bool {
        if image.is_lazy_generated() {
            return false;
        }
        #[cfg(feature = "gl-host")]
        if let Some(context) = self.context.as_mut() {
            return image.is_texture_backed() && image.is_valid(Some(context.as_recorder()));
        }
        // Skia 0.97 requires a CPU recorder for Raster::isValid; null is
        // not a raster probe. Peek checks resident pixels without reading
        // back or decoding an image. Never probe a GPU image this way.
        !image.is_texture_backed() && image.peek_pixels().is_some()
    }

    fn draw(
        &mut self,
        target: &mut Surface,
        shader: Shader,
        pass: Pass,
    ) -> Result<Image, PenSdfError> {
        let mut paint = Paint::default();
        paint.set_shader(shader).set_blend_mode(BlendMode::Src);
        let canvas = target.canvas();
        // New compatible surfaces have no inherited clip. Resets affect only
        // the offscreen, and entry coords are already at texel centers.
        canvas.reset_matrix();
        canvas.draw_paint(&paint);
        // Unlike the no-parameter Rust wrapper, the full-bounds overload
        // returns Option instead of unwrapping a failed native snapshot.
        let image = target
            .image_snapshot_with_bounds(IRect::from_size(self.info.dimensions()))
            .ok_or(PenSdfError::Snapshot(pass.name()))?;
        if image.image_info() != &self.info || !self.matches_image(&image) {
            return Err(PenSdfError::Snapshot(pass.name()));
        }
        Ok(image)
    }
}

fn raw_child(
    image: &Image,
    filter: FilterMode,
    mipmaps: MipmapMode,
    local: Option<&Matrix>,
) -> Option<Shader> {
    image.to_raw_shader(
        (TileMode::Clamp, TileMode::Clamp),
        SamplingOptions::new(filter, mipmaps),
        local,
    )
}

fn alpha_field(
    canvas: &Canvas,
    targets: &mut FieldTargets,
    tile: FieldTile,
    coverage: &Image,
    effects: &mut PenSdfEffects,
) -> Result<Image, PenSdfError> {
    if coverage.dimensions().is_empty()
        || coverage.color_type() == ColorType::Unknown
        || coverage.color_type().is_always_opaque()
        || !matches!(
            coverage.alpha_type(),
            AlphaType::Premul | AlphaType::Unpremul
        )
    {
        return Err(PenSdfError::InvalidCoverage);
    }
    if !targets.matches_image(coverage) {
        return Err(PenSdfError::IncompatibleCoverage);
    }
    let [w, h] = tile.seed_uniforms();
    let scale = (w / coverage.width() as f32, h / coverage.height() as f32);
    let image_to_field = Matrix::scale(scale);
    let mipmaps = if (scale.0 < 1.0 || scale.1 < 1.0) && coverage.has_mipmaps() {
        MipmapMode::Linear
    } else {
        MipmapMode::None
    };
    let coverage = raw_child(coverage, FilterMode::Linear, mipmaps, Some(&image_to_field))
        .ok_or(PenSdfError::Shader("coverage child"))?;
    let mut ping = targets.allocate(canvas)?;
    let mut pong = targets.allocate(canvas)?;
    let seed = effects.shader(
        Pass::Seed,
        &tile.seed_uniforms(),
        &[coverage.clone().into()],
    )?;
    let mut previous = targets.draw(&mut ping, seed, Pass::Seed)?;
    let mut advance =
        |pass: Pass, uniforms: &[f32], alpha: Option<&Shader>| -> Result<(), PenSdfError> {
            let read = raw_child(&previous, FilterMode::Nearest, MipmapMode::None, None)
                .ok_or(PenSdfError::Shader(pass.name()))?;
            let shader = if let Some(alpha) = alpha {
                effects.shader(pass, uniforms, &[read.into(), alpha.clone().into()])?
            } else {
                effects.shader(pass, uniforms, &[read.into()])?
            };
            previous = targets.draw(&mut pong, shader, pass)?;
            std::mem::swap(&mut ping, &mut pong);
            Ok(())
        };
    for step in tile.jump_steps() {
        advance(Pass::Jump, &[step as f32], None)?;
    }
    advance(Pass::Distance, &tile.distance_uniforms(), Some(&coverage))?;
    drop(coverage);
    for axis in pen_sdf::GAUSSIAN_AXES {
        advance(Pass::Gaussian, &axis, None)?;
    }
    advance(Pass::Scharr, &[], None)?;
    Ok(previous)
}

#[cfg(test)]
#[path = "frame_pen_sdf_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "frame_pen_sdf_binding_tests.rs"]
mod binding_tests;
