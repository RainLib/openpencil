//! Session-only focus for the mixed Inspector's non-text Stroke selectors.

use crate::{selection::SelectionState, EditorState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeEdge {
    Join,
    Cap,
}

#[derive(Clone, Debug)]
pub struct StrokeEdgeFocus {
    pub edge: StrokeEdge,
    /// The highlighted option while the list is open.
    pub option: Option<usize>,
    document: u64,
    page: usize,
    selection: SelectionState,
}

impl StrokeEdgeFocus {
    pub fn new(state: &EditorState, edge: StrokeEdge, option: Option<usize>) -> Self {
        Self {
            edge,
            option,
            document: state.document_generation(),
            page: state.ui.active_page_index,
            selection: state.selection.clone(),
        }
    }

    pub fn owns(&self, state: &EditorState) -> bool {
        self.document == state.document_generation()
            && self.page == state.ui.active_page_index
            && self.selection == state.selection
            && state.ui.property_focus.is_none()
            && !state.chat.focused
    }
}
