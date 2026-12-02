//! Editor-UI overlay + panel state for `EditorState`.
//!
//! This module owns the widget-layer state beyond [`crate::ui_draft`]:
//! menus, modals, panels, preferences, hover targets, and pending host
//! actions. Painting and hit-testing stay in the UI layer. Its plain-data
//! types keep `op-editor-core` wasm32-clean.
//!
//! This public spine re-exports [`EditorUiState`] and the shared surface;
//! implementations live in sibling modules without changing import paths:
//!
//! Public submodules group chrome, picker, Git, panel, and slide-navigation
//! data. Private `defaults`, `methods`, `state`, and `tests` modules hold
//! the struct definition, its implementations, and regression coverage.

pub mod chrome;
pub mod dashboard;
mod defaults;
#[cfg(not(target_arch = "wasm32"))]
pub mod document_tabs;
pub mod editor_chrome_motion;
pub mod editor_menus;
mod exports;
pub mod git_panel;
pub mod groups;
pub mod home;
pub mod onboarding;
pub mod home_example_draft;
pub mod inspector_presentation;
pub mod layer_copy_feedback;
pub mod left_assets;
mod methods;
pub mod mixed_stroke_edges;
mod motion_inspector;
pub mod motion_timeline;
pub mod pickers;
pub mod run_settings;
mod shader_catalog_controls;
pub mod slide_camera;
pub mod slides_panel_state;
mod state;
#[cfg(test)]
mod tests;
pub mod top_bar_tip_motion;
pub mod workspace;

pub use exports::*;
pub use shader_catalog_controls::{ShaderCatalogAction, ShaderCatalogControl};
pub use state::EditorUiState;
