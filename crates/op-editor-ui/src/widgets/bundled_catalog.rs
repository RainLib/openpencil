//! The opening camera for the trusted bundled component catalogue.

use op_editor_core::{viewport::ZoomRange, EditorState, PenNodeExt, Viewport};

use super::host_canvas_geometry::{canvas_origin, usable_canvas_rect};
use crate::Point2D;

/// Only used for the first library mount. Explicit Fit, later resizes,
/// tab switching and editable copies use the ordinary editor camera.
pub fn opening_viewport(state: &EditorState, width: f32, height: f32) -> Option<Viewport> {
    if !state.is_bundled_library() || !state.editor_ui.professional_canvas_visible() {
        return None;
    }
    let root = state
        .active_children()
        .iter()
        .find(|node| node.id_str() == "starter-catalog")?;
    let data = root
        .children()?
        .iter()
        .find(|node| node.id_str() == "cat-data")?;
    let world = Point2D::new(
        (root.base().x? + data.base().x?) as f32,
        (root.base().y? + data.base().y?) as f32,
    );
    let lane_width = data.width_px()? as f32;
    let band = usable_canvas_rect(state, width, height);
    if !world.is_finite()
        || !lane_width.is_finite()
        || lane_width <= 0.0
        || !band.size.is_finite()
        || band.size.min_element() < 64.0
    {
        return None;
    }
    // The measured opening begins 70 px past the left dock and 26.5 px
    // below the top band. Narrow windows fit only the first lane.
    let inset = Point2D::new((band.size.x * 0.20).min(70.0), 26.5);
    let zoom =
        ZoomRange::PROFESSIONAL.clamp(0.4_f32.min((band.size.x - inset.x - 12.0) / lane_width));
    let (x, y) = canvas_origin(state);
    let pan = band.origin + inset - Point2D::new(x, y) - world * zoom;
    pan.is_finite().then_some(Viewport {
        pan_x: pan.x,
        pan_y: pan.y,
        zoom,
    })
}
