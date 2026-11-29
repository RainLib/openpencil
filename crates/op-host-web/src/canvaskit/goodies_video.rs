//! Keep the browser film repaint and the widget's optional painter scoped
//! to this CanvasKit shell. Export surfaces use the ordinary still painter.

use std::rc::Rc;

use op_editor_ui::goodies_video::{self, Painter};
use wasm_bindgen::{closure::Closure, JsCast};

use super::bindings::{set_goodies_video_repaint, OpCk};

pub(super) struct GoodiesVideo {
    canvas: OpCk,
    painter: Painter,
    _repaint: Closure<dyn FnMut()>,
}

impl GoodiesVideo {
    pub(super) fn new(canvas: &OpCk) -> Self {
        let repaint =
            Closure::wrap(Box::new(crate::repaint_coalescer::request) as Box<dyn FnMut()>);
        set_goodies_video_repaint(canvas, Some(repaint.as_ref().unchecked_ref()));
        let draw = canvas.clone();
        let painter: Painter = Rc::new(move |index, url, mime, rect| {
            let Ok(index) = u32::try_from(index) else {
                return false;
            };
            let bounds = [rect.origin.x, rect.origin.y, rect.size.x, rect.size.y];
            draw.draw_goodies_video(index, url, mime, &bounds)
        });
        Self {
            canvas: canvas.clone(),
            painter,
            _repaint: repaint,
        }
    }

    pub(super) fn paint<R>(&self, paint: impl FnOnce() -> R) -> R {
        goodies_video::with_painter(self.painter.clone(), paint)
    }
}

impl Drop for GoodiesVideo {
    fn drop(&mut self) {
        set_goodies_video_repaint(&self.canvas, None);
    }
}
