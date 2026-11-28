//! Native CPU patches for File/Inspector SVG export.

use op_editor_ui::layout_scene::LayoutScene;
use op_editor_ui::svg_export::{serialize_editor_file_svg, SvgBitmap, SvgExportError};

use crate::{encode_surface, raster_surface, scene_painter, ExportError, RasterFormat};

pub(super) fn render(
    state: &op_editor_core::EditorState,
    scene: LayoutScene,
) -> Result<Vec<u8>, ExportError> {
    serialize_editor_file_svg(state, scene, rasterize)
        .map(String::into_bytes)
        .map_err(|error| ExportError::SvgSerialize(error.to_string()))
}

fn rasterize(bitmap: SvgBitmap<'_>) -> Result<Vec<u8>, SvgExportError> {
    let failed = || SvgExportError::FileRasterFailed(bitmap.node.id.clone());
    let image = op_host_native::decode_raster(bitmap.png)
        .ok_or_else(|| SvgExportError::FileImageUnavailable(bitmap.node.id.clone()))?;
    let mut surface = raster_surface(
        (bitmap.size.0 as i32, bitmap.size.1 as i32),
        bitmap.bounds,
        1.0,
        0.0,
        true,
        |canvas| scene_painter::paint_svg_bitmap(canvas, bitmap.node, bitmap.source_id, image),
    )
    .map_err(|_| failed())?;
    encode_surface(&mut surface, RasterFormat::Png).map_err(|_| failed())
}
