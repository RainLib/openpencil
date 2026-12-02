//! Skia render-to-texture on the active renderer. None of these paths reads
//! pixels back: GPU canvases allocate compatible GPU surfaces and snapshots.

use super::{
    skia::{set_color_blend, to_sk_rect},
    NativeFrameBackend,
};
use op_editor_ui::render_backend::{
    TextureBlend, TextureComposite, TextureFilter, TextureInput, TextureLayer, TextureShader,
};
use op_editor_ui::{ImageBlendMode, Rect, RenderBackend};
use skia_safe::{
    image_filters, BlendMode, Color, Color4f, ColorFilter, FilterMode, IPoint, IRect, Image,
    ImageInfo, Matrix, MipmapMode, Paint, RoundOut, SamplingOptions, Surface, TileMode,
};
use std::{cell::RefCell, rc::Rc};

#[path = "frame_texture_shadow.rs"]
mod shadow;

pub(super) struct TextureTarget {
    // Skia's ref-counted handle to the surface that owns this frame's canvas.
    // Keep the handle and the canvas together in the synchronous callback.
    surface: RefCell<Surface>,
    parent_pixels: Option<Image>,
    origin_in_parent: IPoint,
    legacy_layers: RefCell<Vec<usize>>,
    #[cfg(feature = "raster-trace")]
    trace: Option<crate::raster_trace::Layer>,
}

impl NativeFrameBackend<'_> {
    pub(super) fn paint_texture_layer(
        &mut self,
        layer: TextureLayer,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> bool {
        let Some(clip) = self.canvas.device_clip_bounds() else {
            return false;
        };
        let mut ctm = self.canvas.local_to_device_as_3x3();
        let mut region = clip;
        if let Some(bounds) = layer.bounds {
            let (mapped, _) = ctm.map_rect(to_sk_rect(bounds));
            if !mapped.is_finite() || mapped.is_empty() {
                return false;
            }
            let mapped_pixels: IRect = mapped.round_out();
            let Some(intersection) = IRect::intersect(&clip, &mapped_pixels) else {
                return false;
            };
            region = intersection;
        }
        if region.is_empty() || i64::from(region.width()) * i64::from(region.height()) > 16_777_216
        {
            return false;
        }
        let info = ImageInfo::new_n32_premul(region.size(), self.canvas.image_info().color_space());
        let Some(mut offscreen) = self.canvas.new_surface(&info, None) else {
            return false;
        };
        let parent_pixels = if layer.backdrop {
            self.texture.as_deref().and_then(TextureTarget::snapshot)
        } else {
            None
        };
        let origin = IPoint::new(region.left, region.top);
        #[cfg(feature = "raster-trace")]
        let parent_trace = self
            .texture
            .as_ref()
            .and_then(|t| t.trace)
            .unwrap_or(crate::raster_trace::ROOT);
        #[cfg(feature = "raster-trace")]
        let parent_matrix = ctm;
        ctm.post_translate((-(origin.x as f32), -(origin.y as f32)));
        let target = TextureTarget {
            surface: RefCell::new(offscreen.clone()),
            parent_pixels,
            origin_in_parent: origin,
            legacy_layers: RefCell::new(Vec::new()),
            #[cfg(feature = "raster-trace")]
            trace: None,
        };
        #[cfg(feature = "raster-trace")]
        let trace_id;
        let target = {
            let canvas = offscreen.canvas();
            canvas.clear(Color::TRANSPARENT);
            canvas.set_matrix(&ctm.into());
            #[cfg(feature = "raster-trace")]
            let target = {
                trace_id = crate::raster_trace::begin(
                    parent_trace,
                    origin,
                    canvas,
                    &parent_matrix,
                    layer.backdrop,
                );
                TextureTarget {
                    trace: trace_id,
                    ..target
                }
            };
            Rc::new(target)
        };
        {
            // Actual color captures rebind the editor Pen scopes. The
            // mask's independent source is not an editor color target.
            let color = matches!(layer.composite, TextureComposite::Color { .. });
            let mut capture = self.on_compatible_surface(&mut offscreen, Some(target), color);
            capture.with_inherited_scene_painters(|frame| paint(frame));
            #[cfg(feature = "raster-trace")]
            if let Some(trace_id) = trace_id {
                crate::raster_trace::canvas(
                    "layer-end",
                    trace_id,
                    capture.canvas,
                    serde_json::Value::Null,
                );
            }
        }
        if let Some(image) = offscreen.image_snapshot_with_bounds(IRect::from_size(region.size())) {
            let mut paint = Paint::default();
            match layer.composite {
                TextureComposite::Color { opacity, mode } => {
                    paint.set_alpha_f(opacity.clamp(0.0, 1.0));
                    set_color_blend(&mut paint, mode);
                }
                TextureComposite::Mask { luminance } => {
                    paint.set_blend_mode(BlendMode::DstIn);
                    if luminance {
                        paint.set_color_filter(ColorFilter::luma());
                    }
                }
            }
            let save = self.canvas.save();
            #[cfg(feature = "raster-trace")]
            if let Some(trace_id) = trace_id {
                crate::raster_trace::canvas(
                    "composite-before",
                    parent_trace,
                    self.canvas,
                    serde_json::json!({"child": trace_id.id}),
                );
            }
            self.canvas.reset_matrix();
            self.canvas
                .draw_image(image, (origin.x as f32, origin.y as f32), Some(&paint));
            #[cfg(feature = "raster-trace")]
            if let Some(trace_id) = trace_id {
                crate::raster_trace::canvas(
                    "composite-after",
                    parent_trace,
                    self.canvas,
                    serde_json::json!({"child": trace_id.id, "ctm": crate::raster_trace::matrix(&self.canvas.local_to_device_as_3x3())}),
                );
            }
            self.canvas.restore_to_count(save);
        }
        true
    }

    pub(super) fn note_non_sampleable_layer(&mut self) {
        if let Some(target) = self.texture.as_deref() {
            target
                .legacy_layers
                .borrow_mut()
                .push(self.canvas.save_count());
        }
    }

    pub(super) fn note_texture_restore(&mut self) {
        if let Some(bound) = &self.generated_fill {
            bound.effect.note_restore(self.canvas.save_count());
        }
        if let Some(target) = self.texture.as_deref() {
            let mut layers = target.legacy_layers.borrow_mut();
            if layers.last() == Some(&self.canvas.save_count()) {
                layers.pop();
            }
        }
    }

    pub(super) fn draw_captured_shader(&mut self, pass: &TextureShader<'_>) -> bool {
        let Some(target) = self.texture.as_deref() else {
            return false;
        };
        if !target.legacy_layers.borrow().is_empty() {
            return false;
        }
        let local = Matrix::scale_translate(
            (pass.zoom, pass.zoom),
            (pass.bounds.origin.x, pass.bounds.origin.y),
        );
        let to_device = Matrix::concat(&self.canvas.local_to_device_as_3x3(), &local);
        #[cfg(feature = "raster-trace")]
        if let Some(trace_id) = target.trace {
            crate::raster_trace::canvas(
                "shader-before",
                trace_id,
                self.canvas,
                serde_json::json!({"sksl": pass.sksl, "ctm": crate::raster_trace::matrix(&self.canvas.local_to_device_as_3x3()),
                  "toDevice": crate::raster_trace::matrix(&to_device)}),
            );
        }
        let mut source = None;
        let mut children = Vec::with_capacity(pass.children.len());
        let mut extents = Vec::new();
        for (name, input) in pass.children {
            let (image, child_local) = match *input {
                TextureInput::Source => {
                    if source.is_none() {
                        source = target.snapshot();
                    }
                    (source.clone(), to_device.invert())
                }
                TextureInput::Backdrop => {
                    let mut parent = to_device;
                    parent.post_translate((
                        target.origin_in_parent.x as f32,
                        target.origin_in_parent.y as f32,
                    ));
                    (target.parent_pixels.clone(), parent.invert())
                }
                TextureInput::Image(id) => {
                    let Some(image) = self.be.rw().raster_image(id) else {
                        return false;
                    };
                    let matrix = Matrix::scale((
                        pass.bounds.size.x / (pass.zoom * image.width() as f32),
                        pass.bounds.size.y / (pass.zoom * image.height() as f32),
                    ));
                    (Some(image), Some(matrix))
                }
            };
            let (Some(image), Some(child_local)) = (image, child_local) else {
                return false;
            };
            if let Some(slot) = op_editor_core::pen_glsl::texture_extent_uniform(pass.sksl, name) {
                let dims = match input {
                    TextureInput::Image(_) => [image.width() as f32, image.height() as f32],
                    // Source and backdrop occupy the shader's normalized
                    // rect, not the entire (possibly clipped) backing surface.
                    _ => [
                        to_device
                            .map_vector((pass.bounds.size.x / pass.zoom, 0.0))
                            .length()
                            .round()
                            .max(1.0),
                        to_device
                            .map_vector((0.0, pass.bounds.size.y / pass.zoom))
                            .length()
                            .round()
                            .max(1.0),
                    ],
                };
                extents.push((slot, dims));
            }
            #[cfg(feature = "raster-trace")]
            if let Some(trace_id) = target.trace {
                let (kind, origin) = match *input {
                    TextureInput::Source => (0, trace_id.origin),
                    TextureInput::Backdrop => (
                        1,
                        [
                            trace_id.origin[0] - target.origin_in_parent.x,
                            trace_id.origin[1] - target.origin_in_parent.y,
                        ],
                    ),
                    TextureInput::Image(_) => (2, [0, 0]),
                };
                crate::raster_trace::image(
                    "shader-input",
                    trace_id,
                    origin,
                    &image,
                    serde_json::json!({"name": name, "kind": kind, "childMatrix": crate::raster_trace::matrix(&child_local)}),
                );
            }
            let Some(shader) = image.to_shader(
                (TileMode::Decal, TileMode::Decal),
                SamplingOptions::new(FilterMode::Linear, MipmapMode::None),
                &child_local,
            ) else {
                return false;
            };
            children.push((*name, shader.into()));
        }
        let bound;
        let uniforms = if extents.is_empty() {
            pass.uniforms
        } else {
            bound = pass
                .uniforms
                .iter()
                .copied()
                .chain(
                    extents
                        .iter()
                        .map(|(name, values)| (name.as_str(), values.as_slice())),
                )
                .collect::<Vec<_>>();
            &bound
        };
        let Some(shader) = self
            .be
            .rw()
            .build_texture_shader(pass.sksl, uniforms, children, &local)
        else {
            return false;
        };
        let mut paint = Paint::default();
        paint
            .set_shader(shader)
            .set_alpha_f(pass.opacity.clamp(0.0, 1.0))
            .set_anti_alias(true);
        match pass.blend {
            TextureBlend::Replace => {
                paint.set_blend_mode(BlendMode::Src);
            }
            TextureBlend::Color(mode) => set_color_blend(&mut paint, mode),
        }
        self.canvas.draw_rect(to_sk_rect(pass.bounds), &paint);
        #[cfg(feature = "raster-trace")]
        if let Some(trace_id) = target.trace {
            crate::raster_trace::canvas(
                "shader-after",
                trace_id,
                self.canvas,
                serde_json::Value::Null,
            );
            crate::raster_trace::unclipped(trace_id, self.canvas, to_sk_rect(pass.bounds), &paint);
        }
        true
    }

    pub(super) fn filter_texture_layer(&mut self, bounds: Rect, filter: TextureFilter) {
        let Some(target) = self.texture.as_deref() else {
            return;
        };
        let ctm = self.canvas.local_to_device_as_3x3();
        let scale_x = ctm.map_vector((1.0, 0.0)).length();
        let scale_y = ctm.map_vector((0.0, 1.0)).length();
        let sigmas = |sigma: f32| ((sigma * scale_x).min(128.0), (sigma * scale_y).min(128.0));
        let (filter, image, offset, blend) = match filter {
            TextureFilter::Blur { sigma } => (
                image_filters::blur(sigmas(sigma), TileMode::Decal, None, None),
                target.snapshot(),
                (0.0, 0.0),
                BlendMode::Src,
            ),
            TextureFilter::Shadow {
                dx,
                dy,
                sigma,
                color,
                blend_mode,
            } => {
                let offset = ctm.map_vector((dx, dy));
                let sigma = sigmas(sigma);
                let ink = Color4f::new(color.r, color.g, color.b, color.a);
                let source = target.snapshot();
                if blend_mode != ImageBlendMode::Normal
                    && source.as_ref().is_some_and(|source| {
                        shadow::blend(
                            &mut self.be.rw(),
                            self.canvas,
                            bounds,
                            target,
                            source,
                            shadow::ShadowSpec {
                                offset,
                                sigma,
                                ink,
                                blend_mode,
                            },
                        )
                        .is_some()
                    })
                {
                    return;
                }
                (
                    image_filters::drop_shadow(offset, sigma, ink, None, None, None),
                    source,
                    (0.0, 0.0),
                    BlendMode::Src,
                )
            }
            TextureFilter::BackdropBlur { sigma } => (
                image_filters::blur(sigmas(sigma), TileMode::Decal, None, None),
                target.parent_pixels.clone(),
                (
                    -(target.origin_in_parent.x as f32),
                    -(target.origin_in_parent.y as f32),
                ),
                BlendMode::DstOver,
            ),
        };
        let (Some(filter), Some(image)) = (filter, image) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_image_filter(filter).set_blend_mode(blend);
        let save = self.canvas.save();
        self.canvas.clip_rect(to_sk_rect(bounds), None, Some(false));
        self.canvas.reset_matrix();
        self.canvas.draw_image(image, offset, Some(&paint));
        self.canvas.restore_to_count(save);
    }
}

impl TextureTarget {
    pub(super) fn detached(surface: &Surface) -> Rc<Self> {
        Rc::new(Self {
            surface: RefCell::new(surface.clone()),
            parent_pixels: None,
            origin_in_parent: IPoint::new(0, 0),
            legacy_layers: RefCell::new(Vec::new()),
            #[cfg(feature = "raster-trace")]
            trace: None,
        })
    }

    pub(super) fn snapshot(&self) -> Option<Image> {
        // A Surface snapshot cannot read an outstanding SkCanvas saveLayer.
        // Only sample explicit, owned surfaces, never a lower pending layer.
        if !self.legacy_layers.borrow().is_empty() {
            return None;
        }
        let mut surface = self.surface.try_borrow_mut().ok()?;
        let dimensions = IRect::from_wh(surface.width(), surface.height());
        surface.image_snapshot_with_bounds(dimensions)
    }

    pub(super) fn backdrop(&self) -> Option<(Image, IPoint)> {
        if !self.legacy_layers.borrow().is_empty() {
            return None;
        }
        Some((self.parent_pixels.as_ref()?.clone(), self.origin_in_parent))
    }
}
