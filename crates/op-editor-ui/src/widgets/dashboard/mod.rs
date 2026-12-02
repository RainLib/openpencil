//! In-editor Dashboard. Hosts forward chrome input and paint, while every
//! rect, focus rule and file action lives in the same shared view.

mod accessibility;
mod input;
mod layout;
mod paint;

pub(crate) use accessibility::{accessibility_action, extend_accessibility};
pub use accessibility::{DASHBOARD_DIALOG_ID, DASHBOARD_TRIGGER_ID};
pub(crate) use input::{hover, input_motion, key, open, press, scroll};
pub use paint::paint;

#[cfg(test)]
mod tests;
