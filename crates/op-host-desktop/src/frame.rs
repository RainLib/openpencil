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
    browser_divider: Option<f32>,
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
        if let Some(x) = browser_divider {
            // Draw the divider in the dock gap, outside the editor clip.
            let canvas = surface.canvas();
            let save = canvas.save();
            canvas.reset_matrix();
            let paint =
                skia_safe::Paint::new(skia_safe::Color4f::new(0.235, 0.235, 0.258, 1.0), None);
            canvas.draw_rect(
                skia_safe::Rect::from_xywh(
                    (x * dpi).floor(),
                    8.0 * dpi,
                    dpi.max(1.0),
                    (viewport_height - 16.0).max(0.0) * dpi,
                ),
                &paint,
            );
            canvas.restore_to_count(save);
        }
    });
    ctx.present();
}
