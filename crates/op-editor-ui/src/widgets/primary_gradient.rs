//! Measured primary Linear Inspector overlay. The layout is shared by paint,
//! pointer targets, draft focus and the browser/native hosts.

pub(crate) mod accessibility;
pub mod canvas;
mod flow;
mod geometry;
mod host;
mod paint;

pub use accessibility::is_control as is_picker_control;
pub use flow::{
    activate_focused, covers_canvas_point, drag, escape, keep_empty_canvas, owns_format_keyboard,
    press, release, step_format, sync, tab, wheel, Press,
};
pub(crate) use geometry::name_rect;
pub use geometry::{entry_rect, Layout};
pub use host::paint_inspector_overlays;
pub use paint::paint;
pub(crate) use paint::{field as paint_field, paint_entry};

#[cfg(test)]
mod tests;
