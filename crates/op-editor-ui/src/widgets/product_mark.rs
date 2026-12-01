//! The two editable paths from the OpenPencil brand master.

use crate::{Color, Point2D, Rect, RenderBackend};

include!("product_mark_data.rs");

/// Paint the product mark at the current device scale on both native and web.
/// App tiles are a separate export, so chrome never needs a white icon plate
/// or a raster decode placeholder.
pub(crate) fn paint(backend: &mut dyn RenderBackend, bounds: Rect) {
    let size = bounds.size.x.min(bounds.size.y);
    let origin = Point2D::new(
        bounds.origin.x + (bounds.size.x - size) / 2.0,
        bounds.origin.y + (bounds.size.y - size) / 2.0,
    );
    for (path, [red, green, blue]) in PATHS {
        backend.fill_svg_path(path, origin, size, 64.0, Color::rgb_u8(red, green, blue));
    }
}
