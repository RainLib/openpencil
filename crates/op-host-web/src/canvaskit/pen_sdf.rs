//! Shared Web target scope and the generated Fill port.

use std::{cell::RefCell, rc::Rc};

use js_sys::{Array, Float32Array, Function, Object, Reflect, Uint32Array};
use op_editor_ui::pen_effect_painter::with_pen_effect_painter;
use op_editor_ui::pen_sdf;
use op_editor_ui::pen_sdf_painter::{
    with_generated_fill_painter, FillShaderInput, GeneratedFill, GeneratedFillPainter,
};
use op_editor_ui::render_backend::TextureInput;
use op_editor_ui::widgets::canvas_viewport_paint::PenEffectScale;
use op_editor_ui::{Rect, RenderBackend};
use wasm_bindgen::{closure::ScopedClosure, prelude::*, JsCast};

use super::{
    bindings::OpCk, convert::image_blend_mode_code, ops::flatten_shader_uniforms,
    pen_effect::WebEffect, CanvasKitBackend,
};

#[cfg(test)]
mod browser_tests;

#[wasm_bindgen(module = "/src/op_ck_pen_sdf.js")]
extern "C" {
    #[wasm_bindgen(js_name = penSdfFillFactory)]
    fn pen_sdf_fill_factory() -> Function;
}

#[wasm_bindgen(module = "/src/op_ck_bridge.js")]
extern "C" {
    #[wasm_bindgen(js_name = setPenSdfFillFactory)]
    fn set_pen_sdf_fill_factory(factory: &Function, kernels: &Object);
    #[wasm_bindgen(method, catch, js_name = penFillTarget)]
    fn pen_fill_target(this: &OpCk) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = drawGeneratedFill)]
    fn draw_generated_fill_js(
        this: &OpCk,
        target: &JsValue,
        pass: &Object,
        replay: Option<&Function>,
    ) -> Result<bool, JsValue>;
}

fn record(fields: &[(&str, JsValue)]) -> Option<Object> {
    let object = Object::new();
    set_fields(&object, fields)?;
    Some(object)
}

fn set_fields(object: &Object, fields: &[(&str, JsValue)]) -> Option<()> {
    for (key, value) in fields {
        if !Reflect::set(object, &JsValue::from_str(key), value).ok()? {
            return None;
        }
    }
    Some(())
}

pub(super) fn install_factory() {
    let kernels = Object::new();
    // Project just the native binding metadata. Referencing a whole Kernel
    // here would link its embedded source into the Web bundle again.
    macro_rules! binding {
        ($name:literal, $kernel:ident) => {
            ($name, pen_sdf::$kernel.uniforms, pen_sdf::$kernel.children)
        };
    }
    for (name, uniforms, children) in [
        binding!("analytic", ANALYTIC),
        binding!("seed", SEED),
        binding!("jump", JUMP),
        binding!("distance", DISTANCE),
        binding!("gaussian", GAUSSIAN),
        binding!("scharr", SCHARR),
    ] {
        let children: Array = children
            .iter()
            .map(|name| JsValue::from_str(name))
            .collect();
        let count: u32 = uniforms.iter().map(|&(_, count)| count as u32).sum();
        let Some(desc) = record(&[
            (
                "source",
                JsValue::from_str(&super::shader_sources::source(name)),
            ),
            ("uniformFloats", count.into()),
            ("children", children.into()),
        ]) else {
            return;
        };
        if Reflect::set(&kernels, &name.into(), &desc).ok() != Some(true) {
            return;
        }
    }
    set_pen_sdf_fill_factory(&pen_sdf_fill_factory(), &kernels);
}

thread_local! {
    // A nested compatible color layer is a new JS target, even though its
    // Rust Painter is the same object. Track editor ownership separately
    // from the shared per-target port, which is suspended during capture.
    static EDITOR: RefCell<Option<EditorTarget>> = const { RefCell::new(None) };
}

struct EditorTarget {
    ck: OpCk,
    phase: TargetPhase,
}

#[derive(Clone, Copy)]
enum TargetPhase {
    Mounted { root: *const (), dpr: f32 },
    Painting(PenEffectScale),
}

struct TargetScope(Option<EditorTarget>);

impl TargetScope {
    fn enter(owner: Option<EditorTarget>) -> Self {
        Self(EDITOR.with(|slot| slot.replace(owner)))
    }
}

impl Drop for TargetScope {
    fn drop(&mut self) {
        EDITOR.with(|slot| slot.replace(self.0.take()));
    }
}

impl CanvasKitBackend {
    pub(super) fn paint_mounted_editor<R>(
        &mut self,
        paint: impl FnOnce(&mut dyn RenderBackend) -> R,
    ) -> R {
        let _scope = TargetScope::enter(Some(EditorTarget {
            ck: self.ck.clone(),
            phase: TargetPhase::Mounted {
                root: target_id(self),
                dpr: self.dpr,
            },
        }));
        paint(self)
    }

    pub(super) fn with_pen_scope<R>(
        &mut self,
        scale: PenEffectScale,
        paint: impl FnOnce(&mut dyn RenderBackend) -> R,
    ) -> R {
        let (ck, dpr) = (self.ck.clone(), self.dpr);
        paint_pen_scope(self, &ck, dpr, scale, paint)
    }

    pub(super) fn paint_pen_color_target(
        &mut self,
        is_color: bool,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) {
        if !is_color {
            // A color layer inside a mask stays unsupported as well.
            let _scope = TargetScope::enter(None);
            return paint(self);
        }
        let scale = EDITOR.with(|slot| {
            slot.borrow()
                .as_ref()
                .filter(|owner| Object::is(owner.ck.as_ref(), self.ck.as_ref()))
                .and_then(|owner| match owner.phase {
                    TargetPhase::Painting(scale) => Some(scale),
                    TargetPhase::Mounted { .. } => None,
                })
        });
        if let Some(scale) = scale {
            let (ck, dpr) = (self.ck.clone(), self.dpr);
            paint_current_pen_target(self, &ck, dpr, scale, paint);
        } else {
            paint(self);
        }
    }
}

fn target_id(active: &dyn RenderBackend) -> *const () {
    // Equality only. The typed CanvasKit handle is kept independently.
    std::ptr::from_ref(active).cast()
}

pub(crate) fn paint_editor_canvas_with_pen<R>(
    active: &mut dyn RenderBackend,
    zoom: f32,
    paint: impl FnOnce(&mut dyn RenderBackend) -> R,
) -> R {
    let id = target_id(active);
    let mounted = EDITOR.with(|slot| {
        let owner = slot.borrow();
        let owner = owner.as_ref()?;
        match owner.phase {
            TargetPhase::Mounted { root, dpr } if root == id => Some((owner.ck.clone(), dpr)),
            _ => None,
        }
    });
    if let Some((ck, dpr)) = mounted {
        paint_pen_scope(
            active,
            &ck,
            dpr,
            PenEffectScale::Canvas { zoom, dpr },
            paint,
        )
    } else {
        paint(active)
    }
}

fn paint_pen_scope<R>(
    active: &mut dyn RenderBackend,
    ck: &OpCk,
    dpr: f32,
    scale: PenEffectScale,
    paint: impl FnOnce(&mut dyn RenderBackend) -> R,
) -> R {
    let _scope = TargetScope::enter(Some(EditorTarget {
        ck: ck.clone(),
        phase: TargetPhase::Painting(scale),
    }));
    paint_current_pen_target(active, ck, dpr, scale, paint)
}

fn paint_current_pen_target<R>(
    active: &mut dyn RenderBackend,
    ck: &OpCk,
    dpr: f32,
    scale: PenEffectScale,
    paint: impl FnOnce(&mut dyn RenderBackend) -> R,
) -> R {
    let effect = WebEffect::current(ck, dpr);
    let paint_with_effect = |active: &mut dyn RenderBackend| {
        if let Some(port) = effect {
            with_pen_effect_painter(active, scale, Rc::new(port), |active| paint(active))
        } else {
            paint(active)
        }
    };
    if let Some(target) = target_token(ck.pen_fill_target()) {
        let port = WebFill {
            ck: ck.clone(),
            target,
        };
        with_generated_fill_painter(active, dpr, Rc::new(port), paint_with_effect)
    } else {
        paint_with_effect(active)
    }
}

pub(super) fn target_token(result: Result<JsValue, JsValue>) -> Option<JsValue> {
    result
        .ok()
        .filter(|value| !value.is_null() && !value.is_undefined())
}

struct WebFill {
    ck: OpCk,
    target: JsValue,
}

pub(super) fn float_values(values: &[f32]) -> JsValue {
    Float32Array::from(values).into()
}

pub(super) fn rect_values(bounds: Rect) -> JsValue {
    float_values(&[
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.x,
        bounds.size.y,
    ])
}

pub(super) fn map_values(map: pen_sdf::ScaleTranslate) -> JsValue {
    float_values(&[
        map.scale[0],
        map.scale[1],
        map.translate[0],
        map.translate[1],
    ])
}

pub(super) fn shader_packet<'a>(
    sksl: &str,
    uniforms: &[(&str, &[f32])],
    children: impl Iterator<Item = (&'a str, Option<&'a str>, [u32; 3])>,
    fields: &[(&str, JsValue)],
) -> Option<Object> {
    let (names, values, arities) = flatten_shader_uniforms(uniforms);
    let slots = Array::new();
    let extents = Array::new();
    let mut inputs = Vec::with_capacity(children.size_hint().0 * 3);
    for (name, extent, codes) in children {
        slots.push(&name.into());
        extents.push(&extent.map(JsValue::from_str).unwrap_or(JsValue::NULL));
        inputs.extend(codes);
    }
    let packet = record(&[
        ("sksl", sksl.into()),
        ("names", names.into()),
        ("values", float_values(&values)),
        ("arities", Uint32Array::from(arities.as_slice()).into()),
        ("inputs", Uint32Array::from(inputs.as_slice()).into()),
        ("slots", slots.into()),
        ("textureExtents", extents.into()),
    ])?;
    set_fields(&packet, fields)?;
    Some(packet)
}

fn encoded_draw(draw: &GeneratedFill<'_, '_>, analytic: Option<&[f32; 8]>) -> Option<Object> {
    let children = draw.children.iter().map(|child| {
        let codes = match child.input {
            FillShaderInput::Authored(TextureInput::Source) => [0, 0, 0],
            FillShaderInput::Authored(TextureInput::Backdrop) => [1, 0, 0],
            FillShaderInput::Authored(TextureInput::Image(id)) => [2, id as u32, (id >> 32) as u32],
            FillShaderInput::GeometrySdf => [3, 0, 0],
        };
        (child.name, child.extent_uniform.as_deref(), codes)
    });
    let binding = draw.plan.binding();
    shader_packet(
        draw.sksl,
        draw.uniforms,
        children,
        &[
            ("bounds", rect_values(draw.bounds)),
            ("zoom", draw.zoom.into()),
            ("opacity", draw.opacity.into()),
            ("blend", image_blend_mode_code(draw.blend).into()),
            (
                "tile",
                Uint32Array::from(binding.tile().pixels().as_slice()).into(),
            ),
            ("fieldToFragment", map_values(binding.image_to_fragment())),
            (
                "analytic",
                analytic.map_or(JsValue::NULL, |values| float_values(values)),
            ),
            ("paintToCapture", map_values(draw.plan.coverage_to_pixels())),
            (
                "distanceUniforms",
                float_values(&binding.tile().distance_uniforms()),
            ),
        ],
    )
}

impl GeneratedFillPainter for WebFill {
    fn draw_generated_fill(&self, _: &mut dyn RenderBackend, draw: &GeneratedFill<'_, '_>) -> bool {
        let analytic = draw.plan.analytic().map(|(_, field)| field.uniforms());
        let Some(pass) = encoded_draw(draw, analytic.as_ref()) else {
            return false;
        };
        if analytic.is_some() {
            return self
                .ck
                .draw_generated_fill_js(&self.target, &pass, None)
                .unwrap_or(false);
        }
        // JS redirects this bridge to an AA compatible target for this one
        // synchronous callback. Do not set DPR or start a frame there: R236
        // has already installed the exact per-axis map on its new canvas.
        let [width, height] = draw.plan.binding().tile().pixels();
        let mut detached = CanvasKitBackend {
            ck: self.ck.clone(),
            dpr: 1.0,
            quantize_rect_colors: false,
            logical_w: width,
            logical_h: height,
        };
        let mut replay = || draw.plan.paint_coverage(&mut detached);
        let callback = ScopedClosure::<dyn FnMut()>::borrow_mut_assert_unwind_safe(&mut replay);
        self.ck
            .draw_generated_fill_js(&self.target, &pass, Some(callback.as_ref().unchecked_ref()))
            .unwrap_or(false)
    }
}
