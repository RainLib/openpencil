//! Optional native batch for the canvas' individually positioned glyphs.
//! Only the exact active color target may consume the run. Export, mask and
//! other unbound painters keep their ordinary per-character operations.

use crate::{Color, Point2D, RenderBackend};
use std::{cell::RefCell, rc::Rc};

pub struct TrackedText<'a> {
    pub text: &'a str,
    pub family: &'a str,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub ink: Color,
    pub origin: Point2D,
    pub tracking: f32,
    pub justify: f32,
}

pub trait TrackedTextPainter {
    /// Return the next cursor and the end of the last glyph. If unsupported,
    /// return None before emitting any pixels.
    fn draw_tracked_text(&self, text: &TrackedText<'_>) -> Option<(f32, f32)>;
}

struct Binding(*const (), Rc<dyn TrackedTextPainter>);
thread_local! { static ACTIVE: RefCell<Option<Binding>> = const { RefCell::new(None) }; }

struct Restore(Option<Binding>);
impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.with(|slot| slot.replace(self.0.take()));
    }
}

pub fn with_tracked_text<T: RenderBackend, R>(
    target: &mut T,
    painter: Rc<dyn TrackedTextPainter>,
    paint: impl FnOnce(&mut T) -> R,
) -> R {
    let binding = Binding(std::ptr::from_ref(target).cast(), painter);
    let _restore = Restore(ACTIVE.with(|slot| slot.replace(Some(binding))));
    paint(target)
}

pub(crate) fn try_draw(target: &dyn RenderBackend, text: &TrackedText<'_>) -> Option<(f32, f32)> {
    let id = std::ptr::from_ref(target).cast();
    ACTIVE.with(|slot| {
        let binding = slot.borrow();
        let binding = binding.as_ref().filter(|binding| binding.0 == id)?;
        binding.1.draw_tracked_text(text)
    })
}
