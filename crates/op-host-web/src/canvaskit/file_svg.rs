//! Browser-local CPU patches for File/Inspector SVG export.

use op_editor_ui::svg_export::{SvgBitmap, SvgExportError};
use op_editor_ui::RenderBackend;
use wasm_bindgen::{closure::ScopedClosure, JsCast, JsValue};

use super::{CanvasKitBackend, OpCk};

pub(crate) fn rasterize(
    ck: Option<&OpCk>,
    bitmap: SvgBitmap<'_>,
) -> Result<Vec<u8>, SvgExportError> {
    let failed = || SvgExportError::FileRasterFailed(bitmap.node.id.clone());
    let ck = ck.ok_or_else(failed)?;
    let (lo, hi) = (bitmap.source_id as u32, (bitmap.source_id >> 32) as u32);
    if !ck.validate_file_svg_png(bitmap.png).map_err(|_| failed())?
        || !ck.decode_image(lo, hi, bitmap.png, u32::MAX)
    {
        return Err(SvgExportError::FileImageUnavailable(bitmap.node.id.clone()));
    }
    let (width, height) = bitmap.size;
    let surface = LocalSurface {
        ck,
        handle: ck
            .create_export_surface(width, height)
            .map_err(|_| failed())?,
    };
    let mut backend = CanvasKitBackend {
        ck: ck.clone(),
        dpr: 1.0,
        quantize_rect_colors: true,
        logical_w: width,
        logical_h: height,
    };
    let mut draw = || {
        backend.begin_frame();
        ck.clear(0.0, 0.0, 0.0, 0.0);
        ck.translate(-bitmap.bounds.origin.x, -bitmap.bounds.origin.y);
        crate::widget_host::paint_motion_export_node(&mut backend, bitmap.node, 0);
        backend.end_frame();
    };
    let callback = ScopedClosure::<dyn FnMut()>::borrow_mut_assert_unwind_safe(&mut draw);
    ck.with_export_surface(&surface.handle, callback.as_ref().unchecked_ref())
        .map_err(|_| failed())?;
    Ok(ck
        .encode_file_svg_png(&surface.handle)
        .map_err(|_| failed())?
        .to_vec())
}

struct LocalSurface<'a> {
    ck: &'a OpCk,
    handle: JsValue,
}

impl Drop for LocalSurface<'_> {
    fn drop(&mut self) {
        self.ck.delete_export_surface(&self.handle);
    }
}
