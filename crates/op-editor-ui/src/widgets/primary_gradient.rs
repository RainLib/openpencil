//! Measured primary Linear Inspector overlay. The layout is shared by paint,
//! pointer targets, draft focus and the browser/native hosts.

mod flow;
mod geometry;
mod host;
mod paint;

pub use flow::{
    activate_swatch, drag, escape, keep_empty_canvas, press, release, sync, tab, wheel, Press,
};
pub(crate) use geometry::name_rect;
pub use geometry::{entry_rect, Layout};
pub use host::paint_inspector_overlays;
pub use paint::paint;
pub(crate) use paint::{field as paint_field, paint_entry};

#[cfg(test)]
mod tests;
