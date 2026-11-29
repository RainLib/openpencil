//! A scoped, optional host painter for catalogue media. A gallery can still
//! render its poster on native, on a raster backend, or during export.

use op_editor_core::pen_shader_catalog::Tile;

use crate::Rect;

#[cfg(any(target_arch = "wasm32", test))]
mod host {
    use std::{cell::RefCell, rc::Rc};

    use super::Rect;

    pub type Painter = Rc<dyn Fn(usize, &str, &str, Rect) -> bool>;

    thread_local! {
        static CURRENT: RefCell<Option<Painter>> = const { RefCell::new(None) };
    }

    struct Restore(Option<Painter>);

    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|slot| slot.replace(self.0.take()));
        }
    }

    /// Limit the host painter to this editor frame, not later export passes.
    pub fn with_painter<R>(painter: Painter, paint: impl FnOnce() -> R) -> R {
        let _restore = Restore(CURRENT.with(|slot| slot.replace(Some(painter))));
        paint()
    }

    pub(super) fn with_current<R>(f: impl FnOnce(&Painter) -> R) -> Option<R> {
        CURRENT.with(|slot| Some(f(slot.borrow().as_ref()?)))
    }

    #[cfg(test)]
    #[test]
    fn painter_is_bound_only_to_its_own_frame() {
        let current = || with_current(|p| p(0, "", "", Rect::xywh(0.0, 0.0, 1.0, 1.0)));
        assert_eq!(current(), None);
        with_painter(Rc::new(|_, _, _, _| true), || {
            assert_eq!(current(), Some(true));
            with_painter(Rc::new(|_, _, _, _| false), || {
                assert_eq!(current(), Some(false));
            });
            assert_eq!(current(), Some(true));
        });
        assert_eq!(current(), None);
    }
}

#[cfg(target_arch = "wasm32")]
pub use host::{with_painter, Painter};

pub(crate) fn paint_tile(index: usize, tile: &Tile, rect: Rect) {
    #[cfg(target_arch = "wasm32")]
    host::with_current(|painter| {
        if let (Some(url), Some(mime)) = (tile.video_url(), tile.video_mime_type()) {
            painter(index, &url, mime, rect);
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (index, tile, rect);
}
