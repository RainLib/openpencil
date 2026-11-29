//! Session-only focus for the Inspector's non-text Stroke selectors.

use crate::{selection::SelectionState, EditorState, NodeId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeEdge {
    Join,
    Cap,
    Position,
    Style,
    EffectsAdd,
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

/// Session-only layout fact from the hosts' resolved canvas scene. Legacy
/// inspector walkers also need the Cap row height when they have no scene
/// argument (scroll, hover and popovers). Never persisted or snapshotted.
#[derive(Clone, Debug)]
pub struct OpenStrokeCapLayout {
    document: u64,
    revision: u64,
    page: usize,
    anchor: NodeId,
    supported: bool,
}

impl OpenStrokeCapLayout {
    pub fn new(state: &EditorState, supported: bool) -> Self {
        Self {
            document: state.document_generation(),
            revision: state.document_revision(),
            page: state.ui.active_page_index,
            anchor: state.selection.anchor.clone(),
            supported,
        }
    }

    pub fn for_selection(&self, state: &EditorState) -> Option<bool> {
        (self.document == state.document_generation()
            && self.revision == state.document_revision()
            && self.page == state.ui.active_page_index
            && state.selection_count() == 1
            && self.anchor == state.selection.anchor)
            .then_some(self.supported)
    }
}
