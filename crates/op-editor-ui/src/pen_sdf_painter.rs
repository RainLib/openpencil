//! Optional RenderBackend port for geometry-generated Pen shader fills.
//! The base Jian Painter and its ordinary texture contract are unchanged.

use std::{cell::RefCell, rc::Rc};

use crate::render_backend::TextureInput;
use crate::widgets::pen_sdf_fill::FillSdfPlan;
use crate::{ImageBlendMode, Rect, RenderBackend};

#[derive(Clone, Copy, Debug)]
pub enum FillShaderInput {
    /// Resolve through the existing layer source, backdrop or bitmap path.
    Authored(TextureInput),
    /// Bind the one context-owned F16 image produced from this draw's plan.
    GeometrySdf,
}

pub struct FillShaderChild<'a> {
    pub name: &'a str,
    pub input: FillShaderInput,
    /// R223 `textureSize` slot, if declared. The shared draw supplies the
    /// generated extent; the host resolves authored extents as usual.
    pub extent_uniform: Option<String>,
}

pub struct GeneratedFill<'draw, 'geometry> {
    /// In the active painter's coordinates. Zoom is painter units per
    /// logical unit, independent of the field's camera-DPR density.
    pub bounds: Rect,
    pub zoom: f32,
    pub plan: &'draw FillSdfPlan<'geometry>,
    pub sksl: &'draw str,
    pub uniforms: &'draw [(&'draw str, &'draw [f32])],
    /// All declared slots in SkSL order, including repeated field slots.
    pub children: &'draw [FillShaderChild<'draw>],
    /// Only this paint's opacity and blend. The shared stack owns node opacity.
    pub opacity: f32,
    pub blend: ImageBlendMode,
}

/// Host capability for one active RenderBackend target. Keep native/JS
/// handles in this port, not in the shared scene or the ordinary image cache.
pub trait GeneratedFillPainter {
    /// Prepare every child before drawing. On `false` leave the destination
    /// and the painter's state unchanged, including on allocation, context,
    /// reflection, or ordinary child failure. A successful call draws once
    /// under the shared output clip with the requested opacity and blend.
    /// Do not retain the borrowed draw or its replay callback after returning.
    ///
    /// Use the analytic descriptor when valid or replay `plan.paint_coverage`
    /// on a new transparent AA Painter at `plan.coverage_to_pixels()`. Never
    /// replay on `active` or read its RGB/alpha for the field. Hold the owned
    /// signed RGBA_F16 image on the same context through the draw and use it
    /// for every `GeometrySdf` slot. Resolve
    /// Source and Backdrop independently on the current ordinary layer.
    fn draw_generated_fill(
        &self,
        active: &mut dyn RenderBackend,
        draw: &GeneratedFill<'_, '_>,
    ) -> bool;
}

#[derive(Clone)]
pub(crate) struct Scope {
    target: *const (),
    pub camera_dpr: f32,
    pub painter: Rc<dyn GeneratedFillPainter>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

struct Restore(Option<Scope>);

impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.with(|slot| slot.replace(self.0.take()));
    }
}

fn with_scope<R>(scope: Option<Scope>, paint: impl FnOnce() -> R) -> R {
    let _restore = Restore(ACTIVE.with(|slot| slot.replace(scope)));
    paint()
}

/// Opt in for a synchronous paint against this target. A compatible texture
/// layer is a new target: its Painter must install its own port around replay.
/// Omit the scope for unsupported targets. An invalid camera DPR also declines.
pub fn with_generated_fill_painter<R>(
    active: &mut dyn RenderBackend,
    camera_dpr: f32,
    painter: Rc<dyn GeneratedFillPainter>,
    paint: impl FnOnce(&mut dyn RenderBackend) -> R,
) -> R {
    with_scope(make_scope(active, camera_dpr, painter), || paint(active))
}

/// As above, preserving the host's concrete painter type for its own
/// paint callback. The capability still binds to that exact painter.
pub fn with_typed_generated_fill_painter<T: RenderBackend, R>(
    active: &mut T,
    camera_dpr: f32,
    painter: Rc<dyn GeneratedFillPainter>,
    paint: impl FnOnce(&mut T) -> R,
) -> R {
    with_scope(make_scope(active, camera_dpr, painter), || paint(active))
}

fn make_scope(
    active: &dyn RenderBackend,
    camera_dpr: f32,
    painter: Rc<dyn GeneratedFillPainter>,
) -> Option<Scope> {
    (camera_dpr.is_finite() && camera_dpr > 0.0).then_some(Scope {
        target: target_id(active),
        camera_dpr,
        painter,
    })
}

/// Do not accidentally use a parent's host handles during a nested capture.
pub(crate) fn without_painter<R>(paint: impl FnOnce() -> R) -> R {
    with_scope(None, paint)
}

pub(crate) fn current(active: &dyn RenderBackend) -> Option<Scope> {
    let target = target_id(active);
    ACTIVE.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|scope| scope.target == target)
            .cloned()
    })
}

fn target_id(active: &dyn RenderBackend) -> *const () {
    // Identity is used only for equality while the borrowed target lives.
    // The adapter never dereferences a pointer or downcasts a Painter.
    std::ptr::from_ref(active).cast()
}
