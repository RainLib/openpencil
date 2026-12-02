//! Per-frame paint pass for the desktop runner — extracted from
//! `main.rs` to keep that file under the 800-line cap.

use op_editor_ui::widgets::{host_canvas_geometry, paint_canvas_background_extension, PaintCx};
use op_editor_ui::Rect;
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
        let window_width = surface.width() as f32 / dpi;
        let canvas = surface.canvas();
        canvas.clear(skia_safe::Color::BLACK);
        let save = canvas.save();
        canvas.reset_matrix();
        canvas.scale((dpi, dpi));
        // The sidebar's resize target shares the editor background, including
        // the corners outside its native view. Only input owns the gutter.
        if window_width > viewport_width {
            let state = host.editor_state();
            let origin =
                host_canvas_geometry::canvas_rect(state, viewport_width, viewport_height).origin;
            let mut frame = NativeFrameBackend::from_surface(backend, surface);
            paint_canvas_background_extension(
                &mut PaintCx {
                    backend: &mut frame,
                },
                state,
                Rect::xywh(
                    viewport_width,
                    0.0,
                    window_width - viewport_width,
                    viewport_height,
                ),
                origin,
            );
        }
        surface.canvas().clip_rect(
            skia_safe::Rect::from_wh(viewport_width, viewport_height),
            None,
            Some(false),
        );
        {
            let mut frame = NativeFrameBackend::from_surface(backend, surface);
            host.paint(&mut frame, viewport_width, viewport_height);
        }
        surface.canvas().restore_to_count(save);
    });
    ctx.present();
}
