//! Shared Pen cuts on Skia color targets. The only destination operation
//! is the final draw, after the detached replays and child bindings succeed.

use super::{
    frame_generated_fill::{compatible, texture_context_matches, FillTarget},
    frame_pen_sdf::{self, PenSdfInput},
    frame_resources::FrameRenderer,
    frame_texture::TextureTarget,
    skia::{set_color_blend, to_sk_rect, to_skia_blend_mode},
    NativeBackend, NativeFrameBackend,
};
use op_editor_core::pen_glsl::texture_extent_uniform;
use op_editor_ui::{
    pen_effect_painter::{
        with_pen_effect_painter, PenEffectComposition, PenEffectDraw, PenEffectInput,
        PenEffectPainter, PenEffectSource,
    },
    pen_sdf::ScaleTranslate,
    widgets::canvas_viewport_paint::PenEffectScale,
    ImageBlendMode, RenderBackend,
};
use skia_safe::{
    AlphaType, Canvas, Color, ColorType, Contains, FilterMode, IRect, Image, ImageInfo, Matrix,
    MipmapMode, Paint, Rect, SamplingOptions, Shader, Surface, TileMode,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};

#[path = "frame_pen_effect_stage.rs"]
mod stage;

#[derive(Default)]
pub(super) struct EffectTarget {
    scale: Cell<Option<PenEffectScale>>,
    // Scratch has its own device scale. Vector Fill keeps the receiving
    // camera DPR or the explicit raster density for its geometry field.
    painter_dpi: Option<f32>,
    pub(super) fill_dpr: Cell<Option<f32>>,
    replay_lower: Option<Rc<LowerScene>>,
    mask_layers: RefCell<Vec<usize>>,
}

impl EffectTarget {
    pub(super) fn child(&self) -> Self {
        Self {
            scale: Cell::new(self.scale.get().filter(|_| !self.is_mask())),
            painter_dpi: self.painter_dpi,
            fill_dpr: Cell::new(self.fill_dpr.get()),
            replay_lower: self.replay_lower.clone(),
            ..Self::default()
        }
    }

    pub(super) fn detached(
        scale: PenEffectScale,
        painter_dpi: f32,
        fill_dpr: f32,
        lower: Rc<LowerScene>,
    ) -> Self {
        Self {
            scale: Cell::new(Some(scale)),
            painter_dpi: Some(painter_dpi),
            fill_dpr: Cell::new(Some(fill_dpr)),
            replay_lower: Some(lower),
            mask_layers: RefCell::new(Vec::new()),
        }
    }

    fn is_mask(&self) -> bool {
        !self.mask_layers.borrow().is_empty()
    }

    pub(super) fn note_restore(&self, count: usize) {
        let mut mask = self.mask_layers.borrow_mut();
        if mask.last() == Some(&count) {
            mask.pop();
        }
    }
}

struct RestoreValue<'a, T: Copy>(&'a Cell<T>, T);

impl<T: Copy> Drop for RestoreValue<'_, T> {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

impl NativeFrameBackend<'_> {
    #[cfg(any(feature = "widget-host", test))]
    pub(crate) fn with_editor_scene_painters<R>(
        &mut self,
        zoom: f32,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.with_scene_painters(
            Some(PenEffectScale::Canvas {
                zoom,
                dpr: self.dpi_scale(),
            }),
            paint,
        )
    }

    /// Opt in on an owned raster output whose canvas already carries the
    /// given scale. The shared painter still runs at zoom 1. Set Fill's
    /// field density independently so ordinary primitives keep their
    /// existing painter DPI and do not apply the export scale twice.
    pub fn with_raster_scene_painters<R>(
        &mut self,
        scale: f32,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let Some(target) = self.generated_fill.as_ref().cloned() else {
            return paint(self);
        };
        if !scale.is_finite() || scale <= 0.0 {
            return paint(self);
        }
        let dpr = &target.effect.fill_dpr;
        let _restore = RestoreValue(dpr, dpr.replace(Some(scale)));
        self.with_scene_painters(Some(PenEffectScale::Raster(scale)), paint)
    }

    fn with_scene_painters<R>(
        &mut self,
        scale: Option<PenEffectScale>,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.with_generated_fills(|frame| {
            let Some((scale, target)) = scale.zip(frame.generated_fill.as_ref().cloned()) else {
                return paint(frame);
            };
            if !target.painting.get() || target.effect.is_mask() {
                return paint(frame);
            }
            let _restore = RestoreValue(
                &target.effect.scale,
                target.effect.scale.replace(Some(scale)),
            );
            op_editor_ui::tracked_text::with_tracked_text(frame, target.clone(), |frame| {
                with_pen_effect_painter(frame, scale, target.clone(), paint)
            })
        })
    }

    pub(super) fn with_inherited_scene_painters<R>(
        &mut self,
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let scale = self
            .generated_fill
            .as_ref()
            .and_then(|target| target.effect.scale.get());
        self.with_scene_painters(scale, paint)
    }

    pub(super) fn painter_dpi(&self) -> f32 {
        self.generated_fill
            .as_ref()
            .and_then(|bound| bound.effect.painter_dpi)
            .unwrap_or_else(|| self.be.read(NativeBackend::dpi_scale))
    }

    pub(super) fn note_mask_source_layer(&mut self) {
        if let Some(bound) = &self.generated_fill {
            bound
                .effect
                .mask_layers
                .borrow_mut()
                .push(self.canvas.save_count());
        }
        self.note_non_sampleable_layer();
    }
}

/// Lower scene for one receiving node. An earlier cut on a new scratch
/// target must keep this reference; it may not snapshot that scratch as
/// backdrop. A descendant being replayed has no original lower-scene
/// snapshot of its own and must decline those inputs.
pub(super) struct LowerScene {
    receiver: String,
    target: Option<Rc<TextureTarget>>,
    painter_to_device: Matrix,
    pixels: OnceCell<Option<Image>>,
}

impl LowerScene {
    fn snapshot(&self, canvas: &Canvas) -> Option<&Image> {
        self.pixels
            .get_or_init(|| self.target.as_deref()?.snapshot())
            .as_ref()
            .filter(|pixels| valid_image(canvas, pixels))
    }

    fn child(&self, active: &Canvas, draw: &PenEffectDraw<'_>) -> Option<(Shader, [f32; 2])> {
        let image = self.snapshot(active)?;
        let source_bounds = Rect::from_wh(image.width() as f32, image.height() as f32);
        let (crop, _) = self.painter_to_device.map_rect(to_sk_rect(draw.bounds));
        // The available scene is the explicit color capture, not the
        // framebuffer. Don't invent lower pixels beyond its image.
        if !crop.is_finite() || !source_bounds.contains(crop) {
            return None;
        }
        let device_to_capture = Matrix::concat(
            &to_matrix(draw.painter_to_capture),
            &self.painter_to_device.invert()?,
        );
        let mut surface = capture_surface(active, draw)?;
        let mut paint = Paint::default();
        paint.set_shader(image_shader(image, TileMode::Decal, &device_to_capture)?);
        surface.canvas().draw_paint(&paint);
        let image = color_snapshot(&mut surface)?;
        let extent = draw.capture.virtual_extent()?.map(|n| n as f32);
        Some((
            image_shader(
                &image,
                TileMode::Mirror,
                &to_matrix(draw.capture.image_to_fragment()),
            )?,
            extent,
        ))
    }
}

impl PenEffectPainter for FillTarget {
    fn draw_pen_effect(
        &self,
        _: &mut dyn RenderBackend,
        draw: &PenEffectDraw<'_>,
        source: Option<PenEffectSource<'_>>,
    ) -> bool {
        self.prepare_and_draw(draw, source).is_some()
    }
}

impl FillTarget {
    fn prepare_and_draw(
        &self,
        draw: &PenEffectDraw<'_>,
        source: Option<PenEffectSource<'_>>,
    ) -> Option<()> {
        let scale = self
            .effect
            .scale
            .get()
            .filter(|_| self.painting.get() && !self.effect.is_mask())?;
        let mut surface = self.surface.try_borrow_mut().ok()?;
        let canvas = surface.canvas();
        let ctm = canvas.local_to_device_as_3x3();
        let bounds = to_sk_rect(draw.bounds);
        let local = Matrix::scale_translate(
            (draw.zoom, draw.zoom),
            (draw.logical_origin.x, draw.logical_origin.y),
        );
        if !bounds.is_finite()
            || bounds.is_empty()
            || draw.zoom <= 0.0
            || !affine(&local)
            || !affine(&ctm)
            || !draw.shader_opacity.is_finite()
        {
            return None;
        }
        let (lower, opacity, blend, backdrop) = match &draw.composition {
            PenEffectComposition::Outer {
                opacity,
                blend,
                backdrop,
            } if opacity.is_finite() => (
                Rc::new(LowerScene {
                    receiver: draw.receiver.to_owned(),
                    target: if self.effect.replay_lower.is_none() {
                        self.capture.clone()
                    } else {
                        None
                    },
                    painter_to_device: ctm,
                    pixels: OnceCell::new(),
                }),
                *opacity,
                *blend,
                backdrop.as_ref(),
            ),
            PenEffectComposition::Object => (
                self.effect
                    .replay_lower
                    .as_ref()
                    .filter(|scene| scene.receiver == draw.receiver)?
                    .clone(),
                1.0,
                ImageBlendMode::Normal,
                None,
            ),
            _ => return None,
        };

        let needs_field = draw
            .children
            .iter()
            .any(|c| c.input == PenEffectInput::SubtreeSdf);
        let needs_source = needs_field
            || draw
                .children
                .iter()
                .any(|c| c.input == PenEffectInput::Object);
        if needs_source != source.is_some()
            || needs_field != draw.field.is_some()
            || needs_field && draw.capture.field() != draw.field
        {
            return None;
        }
        let object = match source {
            Some(source) => {
                Some(self.capture_object(canvas, draw, source, scale, lower.clone())?)
            }
            None => None,
        };
        let shader = self.effect_shader(canvas, draw, &lower, &local, object.as_ref())?;
        let mut ink = Paint::default();
        ink.set_shader(shader).set_anti_alias(true);
        let mut composite = Paint::default();
        set_color_blend(&mut composite, blend);
        if to_skia_blend_mode(blend).is_none() && composite.blender().is_none() {
            return None;
        }
        let alpha = draw.shader_opacity.clamp(0.0, 1.0);
        let opacity = opacity.clamp(0.0, 1.0);
        if let Some(backdrop) = backdrop {
            ink.set_alpha_f(alpha);
            composite.set_alpha_f(opacity);
            stage::draw(
                self, canvas, &lower, backdrop, bounds, &ctm, &ink, &composite,
            )?;
        } else {
            // A shader-only node is already one operation. Fold node
            // alpha into its paint rather than alloc/blit a second tile.
            set_color_blend(&mut ink, blend);
            ink.set_alpha_f(alpha * opacity);
            canvas.draw_rect(bounds, &ink);
        }
        Some(())
    }

    fn capture_object(
        &self,
        canvas: &Canvas,
        draw: &PenEffectDraw<'_>,
        source: PenEffectSource<'_>,
        receiver_scale: PenEffectScale,
        lower: Rc<LowerScene>,
    ) -> Option<Image> {
        let mut surface = capture_surface(canvas, draw)?;
        let mapping = to_matrix(draw.painter_to_capture);
        let dpi = draw.painter_to_capture.scale[0];
        if !affine(&mapping) || dpi <= 0.0 {
            return None;
        }
        // Use the realized local raster density when it reproduces the
        // identical ContentCapture. At a cap or f32 rounding boundary,
        // keep the request so preceding cuts plan exactly the same crop.
        let local_density = dpi * draw.zoom;
        let scale = if draw.capture.domain().effect_capture(local_density) == Some(draw.capture) {
            PenEffectScale::Raster(local_density)
        } else {
            receiver_scale
        };
        let fill_dpr = self
            .effect
            .fill_dpr
            .get()
            .unwrap_or_else(|| self.resources.backend.borrow().dpi_scale());
        surface
            .canvas()
            .clear(Color::TRANSPARENT)
            .set_matrix(&mapping.into());
        let success = {
            let mut frame = NativeFrameBackend::effect_source_frame(
                self,
                &mut surface,
                scale,
                dpi,
                fill_dpr,
                lower,
            );
            // No renderer borrow can cross the shared replay. Real child
            // paint can enter both this port and the generated Fill port.
            frame.with_inherited_scene_painters(|frame| source.paint(frame))
        };
        if !success {
            return None;
        }
        color_snapshot(&mut surface)
    }

    fn effect_shader(
        &self,
        canvas: &Canvas,
        draw: &PenEffectDraw<'_>,
        lower: &LowerScene,
        local: &Matrix,
        object: Option<&Image>,
    ) -> Option<Shader> {
        let mut sdf_child = None;
        let mut object_child = None;
        let mut backdrop_child = None;
        let mut children = Vec::with_capacity(draw.children.len());
        let mut extents = Vec::new();
        for child in draw.children {
            if texture_extent_uniform(draw.sksl, child.name) != child.extent_uniform {
                return None;
            }
            let resource = match child.input {
                PenEffectInput::Object => retained(&mut object_child, || {
                    let placement = to_matrix(draw.capture.image_to_fragment());
                    let extent = draw.capture.virtual_extent()?.map(|n| n as f32);
                    Some((image_shader(object?, TileMode::Decal, &placement)?, extent))
                })?,
                PenEffectInput::SubtreeSdf => retained(&mut sdf_child, || {
                    let binding = draw.field?;
                    let mut effects = self.resources.pen_sdf_effects.try_borrow_mut().ok()?;
                    let field = frame_pen_sdf::materialize(
                        canvas,
                        binding.tile(),
                        PenSdfInput::Coverage(object?),
                        &mut effects,
                    )
                    .ok()?;
                    Some((
                        field.to_fragment_shader(binding).ok()?,
                        binding.virtual_extent().map(|n| n as f32),
                    ))
                })?,
                PenEffectInput::Backdrop => {
                    retained(&mut backdrop_child, || lower.child(canvas, draw))?
                }
                PenEffectInput::Image(id) => {
                    let image = self
                        .resources
                        .backend
                        .try_borrow_mut()
                        .ok()?
                        .raster_image(id)?;
                    if !valid_image(canvas, &image) {
                        return None;
                    }
                    let shader = image_shader(&image, TileMode::Repeat, &Matrix::new_identity())?;
                    (shader, [image.width() as f32, image.height() as f32])
                }
            };
            let (shader, extent) = resource;
            if let Some(name) = child.extent_uniform.as_deref() {
                if matches!(
                    child.input,
                    PenEffectInput::Object | PenEffectInput::SubtreeSdf
                ) {
                    let mut matches = draw.uniforms.iter().filter(|(key, _)| *key == name);
                    if !matches
                        .next()
                        .is_some_and(|(_, value)| *value == extent.as_slice())
                        || matches.next().is_some()
                    {
                        return None;
                    }
                }
                extents.push((name, extent));
            }
            children.push((child.name, shader.into()));
        }
        self.resources
            .backend
            .try_borrow_mut()
            .ok()?
            .build_checked_pen_shader(draw.sksl, draw.uniforms, children, &extents, local)
    }
}

fn retained<T: Clone>(slot: &mut Option<T>, build: impl FnOnce() -> Option<T>) -> Option<T> {
    if slot.is_none() {
        *slot = build();
    }
    slot.clone()
}

fn valid_image(canvas: &Canvas, image: &Image) -> bool {
    image.width() > 0
        && image.height() > 0
        && (image.is_texture_backed() || !image.is_lazy_generated())
        && texture_context_matches(canvas, image)
}

fn affine(matrix: &Matrix) -> bool {
    matrix.is_finite() && !matrix.has_perspective() && matrix.invert().is_some()
}

fn to_matrix(map: ScaleTranslate) -> Matrix {
    let [sx, sy] = map.scale;
    let [tx, ty] = map.translate;
    Matrix::scale_translate((sx, sy), (tx, ty))
}

fn image_shader(image: &Image, tile: TileMode, placement: &Matrix) -> Option<Shader> {
    if !affine(placement) {
        return None;
    }
    image.to_shader(
        (tile, tile),
        SamplingOptions::new(FilterMode::Linear, MipmapMode::None),
        placement,
    )
}

fn capture_surface(active: &Canvas, draw: &PenEffectDraw<'_>) -> Option<Surface> {
    let [width, height] = draw.capture.pixels().map(|n| n as i32);
    color_surface(active, (width, height))
}

fn color_surface(active: &Canvas, dimensions: impl Into<skia_safe::ISize>) -> Option<Surface> {
    let info = ImageInfo::new(
        dimensions,
        ColorType::RGBA8888,
        AlphaType::Premul,
        active.image_info().color_space(),
    );
    active
        .new_surface(&info, None)
        .filter(|surface| surface.image_info() == info && compatible(active, surface))
}

fn color_snapshot(surface: &mut Surface) -> Option<Image> {
    let info = surface.image_info();
    surface
        .image_snapshot_with_bounds(IRect::from_size(info.dimensions()))
        .filter(|image| image.image_info() == &info)
}

#[cfg(test)]
#[path = "frame_pen_effect_tests.rs"]
pub(super) mod tests;
