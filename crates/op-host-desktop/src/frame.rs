//! Per-frame paint pass for the desktop runner — extracted from
//! `main.rs` to keep that file under the 800-line cap.

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{
    NativeFrameBackend, NativeFrameResources, SharedSkiaContext, WidgetHostNative,
};
use std::rc::Rc;

/// Paint pass — clear, scale by DPI, dispatch to the widget host,
/// present the GL surface.
pub fn paint(
    ctx: &mut SharedSkiaContext,
    backend: &Rc<NativeFrameResources>,
    host: &mut WidgetHostNative,
    viewport_width: f32,
    viewport_height: f32,
    dpi: f32,
) {
    ctx.begin_frame();
    ctx.with_surface_frame(|surface, _glow| {
        let canvas = surface.canvas();
        canvas.clear(skia_safe::Color::BLACK);
        let save = canvas.save();
        canvas.reset_matrix();
        canvas.scale((dpi, dpi));
        canvas.clip_rect(
            skia_safe::Rect::from_wh(viewport_width, viewport_height),
            None,
            Some(false),
        );
        {
            let mut frame = NativeFrameBackend::from_surface(backend, surface);
            frame.fill_rect(
                Rect {
                    origin: Point2D::new(0.0, 0.0),
                    size: Point2D::new(viewport_width, viewport_height),
                },
                Color::BLACK,
            );
            host.paint(&mut frame, viewport_width, viewport_height);
        }
        surface.canvas().restore_to_count(save);
    });
    ctx.present();
}
