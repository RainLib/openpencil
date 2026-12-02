//! Web host for the shared Pen effect cut and composition contract.

use js_sys::{Function, Object, Uint32Array};
use op_editor_ui::pen_effect_painter::{
    PenEffectComposition, PenEffectDraw, PenEffectInput, PenEffectPainter, PenEffectSource,
};
use op_editor_ui::widgets::canvas_viewport_paint::PenEffectScale;
use op_editor_ui::RenderBackend;
use wasm_bindgen::{closure::ScopedClosure, prelude::*, JsCast};

use super::{
    bindings::OpCk,
    convert::image_blend_mode_code,
    pen_sdf::{float_values, map_values, rect_values, shader_packet, target_token},
    CanvasKitBackend,
};

#[cfg(test)]
mod browser_tests;

#[wasm_bindgen(module = "/src/op_ck_bridge.js")]
extern "C" {
    #[wasm_bindgen(method, catch, js_name = penEffectTarget)]
    fn pen_effect_target(this: &OpCk) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch, js_name = drawPenEffect)]
    fn draw_pen_effect_js(
        this: &OpCk,
        target: &JsValue,
        pass: &Object,
        replay: Option<&Function>,
        clip_backdrop: Option<&Function>,
    ) -> Result<bool, JsValue>;
}

pub(super) struct WebEffect {
    ck: OpCk,
    target: JsValue,
    dpr: f32,
}

impl WebEffect {
    pub(super) fn current(ck: &OpCk, dpr: f32) -> Option<Self> {
        Some(Self {
            ck: ck.clone(),
            target: target_token(ck.pen_effect_target())?,
            dpr,
        })
    }

    fn painter(&self, [width, height]: [u32; 2]) -> CanvasKitBackend {
        // The JS detour has installed the raster map on its own canvas.
        // Do not start a web frame, insert a DPR transform, or retag fonts.
        CanvasKitBackend {
            ck: self.ck.clone(),
            dpr: self.dpr,
            quantize_rect_colors: false,
            logical_w: width,
            logical_h: height,
        }
    }
}

fn encode(draw: &PenEffectDraw<'_>) -> Option<Object> {
    let children = draw.children.iter().map(|child| {
        let codes = match child.input {
            PenEffectInput::Object => [0, 0, 0],
            PenEffectInput::Backdrop => [1, 0, 0],
            PenEffectInput::Image(id) => [2, id as u32, (id >> 32) as u32],
            PenEffectInput::SubtreeSdf => [3, 0, 0],
        };
        (child.name, child.extent_uniform.as_deref(), codes)
    });
    let (outer, opacity, blend, sigma) = match &draw.composition {
        PenEffectComposition::Outer {
            opacity,
            blend,
            backdrop,
        } => (
            true,
            *opacity,
            image_blend_mode_code(*blend),
            backdrop.as_ref().map_or(0.0, |b| b.sigma),
        ),
        PenEffectComposition::Object => (false, 1.0, 0, 0.0),
    };
    let pixels = |pixels: [u32; 2]| Uint32Array::from(pixels.as_slice()).into();
    shader_packet(
        draw.sksl,
        draw.uniforms,
        children,
        &[
            ("receiver", draw.receiver.into()),
            ("cutIndex", (draw.cut_index as u32).into()),
            ("bounds", rect_values(draw.bounds)),
            (
                "logicalOrigin",
                float_values(&draw.logical_origin.to_array()),
            ),
            ("zoom", draw.zoom.into()),
            ("opacity", draw.shader_opacity.into()),
            ("outer", outer.into()),
            ("rootOpacity", opacity.into()),
            ("rootBlend", blend.into()),
            ("backdropSigma", sigma.into()),
            ("captureTile", pixels(draw.capture.pixels())),
            ("paintToCapture", map_values(draw.painter_to_capture)),
            (
                "objectToFragment",
                map_values(draw.capture.image_to_fragment()),
            ),
            (
                "tile",
                draw.field
                    .map_or(JsValue::NULL, |f| pixels(f.tile().pixels())),
            ),
            (
                "fieldToFragment",
                draw.field
                    .map_or(JsValue::NULL, |f| map_values(f.image_to_fragment())),
            ),
            (
                "distanceUniforms",
                draw.field.map_or(JsValue::NULL, |f| {
                    float_values(&f.tile().distance_uniforms())
                }),
            ),
        ],
    )
}

impl PenEffectPainter for WebEffect {
    fn draw_pen_effect(
        &self,
        _active: &mut dyn RenderBackend,
        draw: &PenEffectDraw<'_>,
        mut source: Option<PenEffectSource<'_>>,
    ) -> bool {
        let Some(pass) = encode(draw) else {
            return false;
        };
        let has_source = source.is_some();
        let mut detached = self.painter(draw.capture.pixels());
        let scale = PenEffectScale::Raster(draw.painter_to_capture.scale[0] * draw.zoom);
        let mut replay = || {
            source.take().is_some_and(|source| {
                // The shared job keeps the same crop at earlier cuts.
                // Descendant receivers use this target's local raster scale.
                detached.with_pen_scope(scale, |active| source.paint(active))
            })
        };
        let replay = has_source.then(|| {
            ScopedClosure::<dyn FnMut() -> bool>::borrow_mut_assert_unwind_safe(&mut replay)
        });
        let backdrop = match &draw.composition {
            PenEffectComposition::Outer { backdrop, .. } => backdrop.as_ref(),
            PenEffectComposition::Object => None,
        };
        let mut clipping = self.painter(draw.capture.pixels());
        let mut clip = || {
            let Some(backdrop) = backdrop else {
                return false;
            };
            // JS activates the output scratch under the real destination CTM.
            // This shape clip applies only to backdrop blur, not the shader.
            (backdrop.clip)(&mut clipping);
            true
        };
        let clip = backdrop.is_some().then(|| {
            ScopedClosure::<dyn FnMut() -> bool>::borrow_mut_assert_unwind_safe(&mut clip)
        });
        self.ck
            .draw_pen_effect_js(
                &self.target,
                &pass,
                replay.as_ref().map(|f| f.as_ref().unchecked_ref()),
                clip.as_ref().map(|f| f.as_ref().unchecked_ref()),
            )
            .unwrap_or(false)
    }
}
