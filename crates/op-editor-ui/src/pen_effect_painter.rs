//! Optional effect port. Host resources stay out of the shared scene and
//! the ordinary texture and generated-fill interfaces.

use std::{cell::RefCell, rc::Rc};

use crate::pen_sdf::{ContentCapture, FieldBinding, ScaleTranslate};
use crate::widgets::canvas_viewport_paint::PenEffectScale;
use crate::{ImageBlendMode, Point2D, Rect, RenderBackend};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenEffectInput {
    Object,
    SubtreeSdf,
    /// Independent lower-scene capture for this receiver, never Object
    /// or a snapshot of the detached replay target.
    Backdrop,
    Image(u64),
}

pub struct PenEffectChild<'a> {
    pub name: &'a str,
    pub input: PenEffectInput,
    pub extent_uniform: Option<String>,
}

type ClipBackdrop<'a> = dyn Fn(&mut dyn RenderBackend) + 'a;

pub struct PenEffectBackdrop<'a> {
    /// Painter units. Prepare the backdrop independently of Object.
    pub sigma: f32,
    /// Only clips the backdrop blur. Do not apply this to the shader
    /// output, which covers the full visual rectangle.
    pub clip: &'a ClipBackdrop<'a>,
}

pub enum PenEffectComposition<'a> {
    Outer {
        opacity: f32,
        blend: ImageBlendMode,
        backdrop: Option<PenEffectBackdrop<'a>>,
    },
    /// Earlier shader at this same receiving root. No root composition
    /// or root backdrop blur. An authored Backdrop still uses its own
    /// resource for the same receiver, not the content tile's pixels.
    Object,
}

pub struct PenEffectDraw<'a> {
    pub receiver: &'a str,
    pub cut_index: usize,
    /// Visual output bounds before the active painter transform. The
    /// active target already has the real ancestor/root transform and clip.
    pub bounds: Rect,
    /// Unpadded logical origin in painter coordinates, not bounds.origin.
    pub logical_origin: Point2D,
    pub zoom: f32,
    pub capture: ContentCapture,
    /// Exact uniform rasterization map for Object's detached canvas.
    /// Object sampling instead uses capture.image_to_fragment().
    pub painter_to_capture: ScaleTranslate,
    /// Materialize this raw field from the same Object alpha. All
    /// SubtreeSdf slots share one field for this cut.
    pub field: Option<FieldBinding>,
    pub sksl: &'a str,
    /// Object and SDF extents are supplied here when declared. Image and
    /// Backdrop extents are resolved on their own host inputs.
    pub uniforms: &'a [(&'a str, &'a [f32])],
    pub children: &'a [PenEffectChild<'a>],
    pub shader_opacity: f32,
    pub composition: PenEffectComposition<'a>,
}

type Replay<'a> = dyn FnMut(&mut dyn RenderBackend) -> bool + 'a;

/// One Object replay, shared by Object and SubtreeSdf at the receiving cut.
pub struct PenEffectSource<'a>(pub(crate) &'a mut Replay<'a>);

impl PenEffectSource<'_> {
    /// Paint on a fresh transparent, compatible color target with the
    /// supplied painter_to_capture map. Establish a new target scope
    /// even if reusing the same Rust painter object. A false result
    /// invalidates the entire capture.
    pub fn paint(self, detached: &mut dyn RenderBackend) -> bool {
        (self.0)(detached)
    }
}

pub trait PenEffectPainter {
    /// Prepare all resources and bind children in declaration order,
    /// with no destination writes before validation. A supplied replay
    /// must succeed on a new compatible target before any commit. Never use destination
    /// alpha, ancestor clips, or the device scissor as Object coverage.
    ///
    /// On success draw over the full visual bounds under the destination
    /// clip. For Outer, apply backdrop blur (if present) before drawing
    /// and composite the completed node once with its opacity/blend.
    /// On false leave destination pixels and painter state unchanged.
    /// Never retain the borrowed draw or source callback.
    fn draw_pen_effect(
        &self,
        active: &mut dyn RenderBackend,
        draw: &PenEffectDraw<'_>,
        source: Option<PenEffectSource<'_>>,
    ) -> bool;
}

pub(crate) struct Scope {
    target: *const (),
    pub scale: PenEffectScale,
    pub painter: Rc<dyn PenEffectPainter>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Rc<Scope>>> = const { RefCell::new(None) };
}

struct Restore(Option<Rc<Scope>>);

impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.with(|slot| slot.replace(self.0.take()));
    }
}

fn with_scope<R>(scope: Option<Rc<Scope>>, paint: impl FnOnce() -> R) -> R {
    let _restore = Restore(ACTIVE.with(|slot| slot.replace(scope)));
    paint()
}

/// Install the capability only for this exact target. A compatible nested
/// color surface must rebind before its callback. Bare painters stay
/// on the existing ordered effect path.
pub fn with_pen_effect_painter<T: RenderBackend + ?Sized, R>(
    active: &mut T,
    scale: PenEffectScale,
    painter: Rc<dyn PenEffectPainter>,
    paint: impl FnOnce(&mut T) -> R,
) -> R {
    let scope = Scope {
        // Equality only, never dereferenced or used to downcast.
        target: std::ptr::from_ref(active).cast(),
        scale,
        painter,
    };
    with_scope(Some(Rc::new(scope)), || paint(active))
}

pub(crate) fn current(active: &dyn RenderBackend) -> Option<Rc<Scope>> {
    let target = std::ptr::from_ref(active).cast();
    ACTIVE.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|scope| scope.target == target)
            .cloned()
    })
}

pub(crate) fn without_painter<R>(paint: impl FnOnce() -> R) -> R {
    with_scope(None, paint)
}
