//! The Web implementation of the shared, target-scoped generated Fill port.

use std::{cell::RefCell, rc::Rc};

use js_sys::{Array, Float32Array, Function, Object, Reflect, Uint32Array};
use op_editor_ui::pen_sdf::{self, Kernel};
use op_editor_ui::pen_sdf_painter::{
    with_generated_fill_painter, FillShaderInput, GeneratedFill, GeneratedFillPainter,
};
use op_editor_ui::render_backend::TextureInput;
use op_editor_ui::RenderBackend;
use wasm_bindgen::{closure::ScopedClosure, prelude::*, JsCast};

use super::{
    bindings::OpCk, convert::image_blend_mode_code, ops::flatten_shader_uniforms, CanvasKitBackend,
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
    for (key, value) in fields {
        if !Reflect::set(&object, &JsValue::from_str(key), value).ok()? {
            return None;
        }
    }
    Some(object)
}

fn kernel(desc: Kernel) -> Option<Object> {
    let children: Array = desc
        .children
        .iter()
        .map(|name| JsValue::from_str(name))
        .collect();
    record(&[
        ("source", desc.source.into()),
        ("uniformFloats", (desc.uniform_floats() as u32).into()),
        ("children", children.into()),
    ])
}

pub(super) fn install_factory() {
    let kernels = Object::new();
    for (name, desc) in [
        ("analytic", pen_sdf::ANALYTIC),
        ("seed", pen_sdf::SEED),
        ("jump", pen_sdf::JUMP),
        ("distance", pen_sdf::DISTANCE),
        ("gaussian", pen_sdf::GAUSSIAN),
        ("scharr", pen_sdf::SCHARR),
    ] {
        let Some(desc) = kernel(desc) else { return };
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
    static EDITOR: RefCell<Option<OpCk>> = const { RefCell::new(None) };
}

struct TargetScope(Option<OpCk>);

impl TargetScope {
    fn enter(owner: Option<OpCk>) -> Self {
        Self(EDITOR.with(|slot| slot.replace(owner)))
    }
}

impl Drop for TargetScope {
    fn drop(&mut self) {
        EDITOR.with(|slot| slot.replace(self.0.take()));
    }
}

impl CanvasKitBackend {
    pub(super) fn paint_editor_with_pen_fills<R>(
        &mut self,
        paint: impl FnOnce(&mut dyn RenderBackend) -> R,
    ) -> R {
        let _scope = TargetScope::enter(Some(self.ck.clone()));
        self.with_current_pen_target(paint)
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
        let editor = EDITOR.with(|slot| {
            slot.borrow()
                .as_ref()
                .is_some_and(|owner| Object::is(owner.as_ref(), self.ck.as_ref()))
        });
        if editor {
            self.with_current_pen_target(paint);
        } else {
            paint(self);
        }
    }

    fn with_current_pen_target<R>(&mut self, paint: impl FnOnce(&mut dyn RenderBackend) -> R) -> R {
        let Ok(target) = self.ck.pen_fill_target() else {
            return paint(self);
        };
        if target.is_null() || target.is_undefined() {
            return paint(self);
        }
        let port = WebFill {
            ck: self.ck.clone(),
            target,
        };
        let dpr = self.dpr;
        with_generated_fill_painter(self, dpr, Rc::new(port), paint)
    }
}

struct WebFill {
    ck: OpCk,
    target: JsValue,
}

fn float_values(values: &[f32]) -> JsValue {
    Float32Array::from(values).into()
}

fn encoded_draw(draw: &GeneratedFill<'_, '_>, analytic: Option<&[f32; 8]>) -> Option<Object> {
    let (names, values, arities) = flatten_shader_uniforms(draw.uniforms);
    let slots = Array::new();
    let extents = Array::new();
    let mut inputs = Vec::with_capacity(draw.children.len() * 3);
    for child in draw.children {
        slots.push(&child.name.into());
        extents.push(
            &child
                .extent_uniform
                .as_deref()
                .map(JsValue::from_str)
                .unwrap_or(JsValue::NULL),
        );
        inputs.extend(match child.input {
            FillShaderInput::Authored(TextureInput::Source) => [0, 0, 0],
            FillShaderInput::Authored(TextureInput::Backdrop) => [1, 0, 0],
            FillShaderInput::Authored(TextureInput::Image(id)) => [2, id as u32, (id >> 32) as u32],
            FillShaderInput::GeometrySdf => [3, 0, 0],
        });
    }
    let b = draw.bounds;
    let binding = draw.plan.binding();
    let map = draw.plan.coverage_to_pixels();
    let field = binding.image_to_fragment();
    let flat = |map: pen_sdf::ScaleTranslate| {
        float_values(&[
            map.scale[0],
            map.scale[1],
            map.translate[0],
            map.translate[1],
        ])
    };
    record(&[
        (
            "bounds",
            float_values(&[b.origin.x, b.origin.y, b.size.x, b.size.y]),
        ),
        ("zoom", draw.zoom.into()),
        ("sksl", draw.sksl.into()),
        ("names", names.into()),
        ("values", float_values(&values)),
        ("arities", Uint32Array::from(arities.as_slice()).into()),
        ("inputs", Uint32Array::from(inputs.as_slice()).into()),
        ("slots", slots.into()),
        ("textureExtents", extents.into()),
        ("opacity", draw.opacity.into()),
        ("blend", image_blend_mode_code(draw.blend).into()),
        (
            "tile",
            Uint32Array::from(binding.tile().pixels().as_slice()).into(),
        ),
        ("fieldToFragment", flat(field)),
        (
            "analytic",
            analytic.map_or(JsValue::NULL, |values| float_values(values)),
        ),
        ("paintToCapture", flat(map)),
        (
            "distanceUniforms",
            float_values(&binding.tile().distance_uniforms()),
        ),
    ])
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
