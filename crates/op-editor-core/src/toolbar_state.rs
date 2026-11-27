//! Transient state shared by the editor rail and its search surfaces.

use crate::tool::Tool;
use jian_core::text_input::TextInputState;

/// One-shot action a toolbar button can dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    Undo,
    Redo,
    ToggleVariablesPanel,
    ToggleDesignPanel,
    ToggleComments,
    ToggleSidebar,
    FindLayers,
    CommandPalette,
}

/// Which toolbar item the cursor is over. `None` on
/// `EditorUiState.toolbar_hover` = no hover wash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarHover {
    Tool(Tool),
    Action(ToolbarAction),
    /// The chevron below the last-used primitive.
    ShapeSlot,
}

/// Mutually exclusive navigation surfaces in the professional editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorNavigationView {
    Commands,
    Layers,
    Zoom,
}

#[derive(Debug, Default, Clone)]
pub struct EditorNavigationState {
    pub view: Option<EditorNavigationView>,
    pub input: TextInputState,
    /// Index of the keyboard or pointer-highlighted result.
    pub active: usize,
    /// First displayed result (keyboard navigation keeps `active` visible).
    pub first: usize,
}

impl EditorNavigationState {
    pub fn close(&mut self) {
        *self = Self::default();
    }

    pub fn toggle(&mut self, view: EditorNavigationView) {
        let already_open = self.view == Some(view);
        self.close();
        if !already_open {
            self.view = Some(view);
        }
    }

    pub fn reset_results(&mut self) {
        self.active = 0;
        self.first = 0;
    }
}

impl crate::editor_ui_state::EditorUiState {
    pub fn inspector_suppressed_by_chrome(&self) -> bool {
        !self.touch_chrome()
            && (self.property_panel_collapsed
                || self.editor_navigation.view == Some(EditorNavigationView::Layers))
    }
}
