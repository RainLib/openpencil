//! The R240 fill port for one native target. R241 materializes coverage
//! independently of the color layer. Only the final draw touches its canvas.

use super::{
    frame_pen_effect::{EffectTarget, LowerScene},
    frame_resources::{FrameRenderer, NativeFrameResources},
    frame_texture::TextureTarget,
    skia::{set_color_blend, to_sk_rect, to_skia_blend_mode},
    NativeBackend, NativeFrameBackend,
};
use op_editor_core::pen_glsl::texture_extent_uniform;
use op_editor_ui::{
    pen_sdf_painter::{
        with_typed_generated_fill_painter, FillShaderInput, GeneratedFill, GeneratedFillPainter,
    },
    render_backend::TextureInput,
    widgets::canvas_viewport_paint::PenEffectScale,
    RenderBackend,
};
use skia_safe::{
    Canvas, ColorType, FilterMode, Image, Matrix, MipmapMode, Paint, SamplingOptions, Shader,
    Surface, TileMode,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) struct FillTarget {
    // These are safe Skia handles to the surface that owns the scoped
    // frame's Canvas, not pointers derived from its erased Painter.
    pub(super) surface: RefCell<Surface>,
    pub(super) capture: Option<Rc<TextureTarget>>,
    pub(super) resources: Rc<NativeFrameResources>,
    pub(super) painting: Cell<bool>,
    pub(super) effect: EffectTarget,
}

struct RestorePainting<'a>(&'a Cell<bool>, bool);

impl Drop for RestorePainting<'_> {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

impl FillTarget {
    fn bind(
        surface: &Surface,
        capture: Option<Rc<TextureTarget>>,
        resources: &Rc<NativeFrameResources>,
        effect: EffectTarget,
    ) -> Rc<Self> {
        Rc::new(Self {
            surface: RefCell::new(surface.clone()),
            capture,
            resources: Rc::clone(resources),
            painting: Cell::new(false),
            effect,
        })
    }
}

impl<'a> NativeFrameBackend<'a> {
    /// Build a frame on the surface its context actually owns. The bare
    /// Canvas constructor remains unbound (vector exports, detached AA, etc.).
    pub fn from_surface(resources: &'a Rc<NativeFrameResources>, surface: &'a mut Surface) -> Self {
        let generated_fill = (surface.image_info().color_type() != ColorType::Unknown)
            .then(|| FillTarget::bind(surface, None, resources, EffectTarget::default()));
        Self {
            be: FrameRenderer::Shared(resources),
            canvas: surface.canvas(),
            texture: None,
            generated_fill,
        }
    }

    pub(super) fn on_compatible_surface<'s>(
        &'s mut self,
        surface: &'s mut Surface,
        capture: Option<Rc<TextureTarget>>,
        color: bool,
    ) -> NativeFrameBackend<'s> {
        let generated_fill = self.generated_fill.as_ref().and_then(|parent| {
            (color && parent.painting.get() && compatible(self.canvas, surface)).then(|| {
                FillTarget::bind(
                    surface,
                    capture.clone(),
                    &parent.resources,
                    parent.effect.child(),
                )
            })
        });
        NativeFrameBackend {
            be: self.be.child(),
            canvas: surface.canvas(),
            texture: capture,
            generated_fill,
        }
    }

    /// Expose the port only during scene paint. A compatible
    /// capture rebinds to its own surface; it never uses the root port.
    pub fn with_generated_fills<R>(&mut self, paint: impl FnOnce(&mut Self) -> R) -> R {
        let Some(target) = self.generated_fill.as_ref().map(Rc::clone) else {
            return paint(self);
        };
        let dpr = target
            .effect
            .fill_dpr
            .get()
            .unwrap_or_else(|| self.dpi_scale());
        if !dpr.is_finite() || dpr <= 0.0 {
            return paint(self);
        }
        let _restore = RestorePainting(&target.painting, target.painting.replace(true));
        with_typed_generated_fill_painter(self, dpr, target.clone(), paint)
    }

    pub(super) fn effect_source_frame<'s>(
        target: &'s FillTarget,
        surface: &'s mut Surface,
        scale: PenEffectScale,
        painter_dpi: f32,
        fill_dpr: f32,
        lower: Rc<LowerScene>,
    ) -> NativeFrameBackend<'s> {
        let capture = TextureTarget::detached(surface);
        let effect = EffectTarget::detached(scale, painter_dpi, fill_dpr, lower);
        let generated_fill = Some(FillTarget::bind(
            surface,
            Some(capture.clone()),
            &target.resources,
            effect,
        ));
        NativeFrameBackend {
            be: FrameRenderer::Shared(&target.resources),
            canvas: surface.canvas(),
            texture: Some(capture),
            generated_fill,
        }
    }
}

impl GeneratedFillPainter for FillTarget {
    fn draw_generated_fill(&self, _: &mut dyn RenderBackend, draw: &GeneratedFill<'_, '_>) -> bool {
        if !self.painting.get() {
            return false;
        }
        let (Ok(mut surface), Ok(mut backend), Ok(mut effects)) = (
            self.surface.try_borrow_mut(),
            self.resources.backend.try_borrow_mut(),
            self.resources.pen_sdf_effects.try_borrow_mut(),
        ) else {
            return false;
        };
        let canvas = surface.canvas();
        let bounds = to_sk_rect(draw.bounds);
        if bounds.is_empty()
            || !bounds.is_finite()
            || !draw.zoom.is_finite()
            || draw.zoom <= 0.0
            || !draw.opacity.is_finite()
        {
            return false;
        }
        let local = Matrix::scale_translate(
            (draw.zoom, draw.zoom),
            (draw.bounds.origin.x, draw.bounds.origin.y),
        );
        let to_device = Matrix::concat(&canvas.local_to_device_as_3x3(), &local);
        if !to_device.is_finite() || to_device.invert().is_none() {
            return false;
        }

        let field = {
            let mut frame = NativeFrameBackend::new(&mut backend, canvas);
            frame.materialize_pen_fill(draw.plan, &mut effects)
        };
        let Ok(field) = field else {
            return false;
        };
        let binding = draw.plan.binding();
        let Ok(generated) = field.to_fragment_shader(binding) else {
            return false;
        };
        let mut source = None;
        let mut children = Vec::with_capacity(draw.children.len());
        let mut extents = Vec::new();
        let mut has_geometry = false;
        for child in draw.children {
            if texture_extent_uniform(draw.sksl, child.name) != child.extent_uniform {
                return false;
            }
            let (shader, extent) = match child.input {
                FillShaderInput::GeometrySdf => {
                    has_geometry = true;
                    let extent = binding.virtual_extent().map(|n| n as f32);
                    if let Some(name) = child.extent_uniform.as_deref() {
                        let mut matches = draw.uniforms.iter().filter(|(key, _)| *key == name);
                        if !matches
                            .next()
                            .is_some_and(|(_, value)| *value == extent.as_slice())
                            || matches.next().is_some()
                        {
                            return false;
                        }
                    }
                    (generated.clone(), extent)
                }
                FillShaderInput::Authored(input) => {
                    let Some(child) = self.authored_child(
                        canvas,
                        &mut backend,
                        draw,
                        &to_device,
                        &mut source,
                        input,
                    ) else {
                        return false;
                    };
                    child
                }
            };
            if let Some(name) = child.extent_uniform.as_deref() {
                extents.push((name, extent));
            }
            children.push((child.name, shader.into()));
        }
        if !has_geometry {
            return false;
        }
        let Some(shader) = backend.build_generated_fill_shader(
            draw.sksl,
            draw.uniforms,
            children,
            &extents,
            &local,
        ) else {
            return false;
        };
        // The shared fill stack already established the exact output clip
        // and owns node opacity. No save/restore, clear or partial draw here.
        let mut paint = Paint::default();
        paint
            .set_shader(shader)
            .set_alpha_f(draw.opacity.clamp(0.0, 1.0))
            .set_anti_alias(true);
        set_color_blend(&mut paint, draw.blend);
        if to_skia_blend_mode(draw.blend).is_none() && paint.blender().is_none() {
            return false;
        }
        canvas.draw_rect(bounds, &paint);
        true
    }
}

impl FillTarget {
    fn authored_child(
        &self,
        canvas: &Canvas,
        backend: &mut NativeBackend,
        draw: &GeneratedFill<'_, '_>,
        to_device: &Matrix,
        source: &mut Option<Image>,
        input: TextureInput,
    ) -> Option<(Shader, [f32; 2])> {
        let size = draw.bounds.size / draw.zoom;
        let device_extent = || {
            // Same logical shader rect as ordinary Native texture fills,
            // not the size of a device-clip-trimmed backing capture.
            [
                to_device
                    .map_vector((size.x, 0.0))
                    .length()
                    .round()
                    .max(1.0),
                to_device
                    .map_vector((0.0, size.y))
                    .length()
                    .round()
                    .max(1.0),
            ]
        };
        let (image, placement, extent) = match input {
            TextureInput::Source => {
                if source.is_none() {
                    *source = self.capture.as_ref()?.snapshot();
                }
                (
                    source.as_ref()?.clone(),
                    to_device.invert()?,
                    device_extent(),
                )
            }
            TextureInput::Backdrop => {
                let target = self.capture.as_ref()?;
                let (image, origin) = target.backdrop()?;
                let mut parent = *to_device;
                parent.post_translate((origin.x as f32, origin.y as f32));
                (image, parent.invert()?, device_extent())
            }
            TextureInput::Image(id) => {
                let image = backend.raster_image(id)?;
                let extent = [image.width() as f32, image.height() as f32];
                let placement = Matrix::scale((size.x / extent[0], size.y / extent[1]));
                (image, placement, extent)
            }
        };
        if !placement.is_finite()
            || placement.invert().is_none()
            || !image.is_texture_backed() && image.is_lazy_generated()
            || image.width() <= 0
            || image.height() <= 0
            || !texture_context_matches(canvas, &image)
        {
            return None;
        }
        let shader = image.to_shader(
            (TileMode::Decal, TileMode::Decal),
            SamplingOptions::new(FilterMode::Linear, MipmapMode::None),
            &placement,
        )?;
        Some((shader, extent))
    }
}

pub(super) fn texture_context_matches(_canvas: &Canvas, image: &Image) -> bool {
    if !image.is_texture_backed() {
        return true;
    }
    #[cfg(feature = "gl-host")]
    {
        _canvas.recording_context().is_some_and(|mut context| {
            !context.abandoned() && image.is_valid(Some(context.as_recorder()))
        })
    }
    #[cfg(not(feature = "gl-host"))]
    false
}

pub(super) fn compatible(_parent: &Canvas, child: &Surface) -> bool {
    if child.image_info().color_type() == ColorType::Unknown {
        return false;
    }
    #[cfg(feature = "gl-host")]
    match (_parent.recording_context(), child.recording_context()) {
        (None, None) => true,
        (Some(mut parent), Some(mut child)) => {
            if parent.abandoned() || child.abandoned() {
                return false;
            }
            // Includes retained editor pan surfaces, not only the ones
            // just allocated via Canvas::new_surface in this call.
            parent
                .as_direct_context()
                .zip(child.as_direct_context())
                .is_some_and(|(parent, child)| parent.id() == child.id())
        }
        _ => false,
    }
    #[cfg(not(feature = "gl-host"))]
    true
}

#[cfg(test)]
#[path = "frame_generated_fill_tests.rs"]
pub(super) mod tests;
