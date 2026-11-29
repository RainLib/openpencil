//! Transient input for Components and Libraries. Never saved with the document.

use jian_core::{scroll::ScrollState, text_input::TextInputState};

use super::slides_panel_state::SlidesReorderScope;
use crate::{render_backend::Point2D, NodeId};

#[derive(Debug, Clone)]
pub struct LeftAssetPress {
    pub row: u64,
    /// Never replay a row from a different document, revision or page.
    pub scope: SlidesReorderScope,
    /// Only authored document origins arm placement. Library rows are taps.
    pub component: Option<ComponentPlacement>,
}

#[derive(Debug, Clone)]
pub struct ComponentPlacement {
    pub origin: NodeId,
    /// A host can replace the whole state and reuse generation/revision numbers.
    pub document_epoch: u64,
    pub press_point: Point2D,
    pub point: Point2D,
    pub dragging: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LeftAssetsState {
    pub search: TextInputState,
    pub scope: Option<u64>,
    pub component_scroll: ScrollState,
    pub library_scroll: ScrollState,
    pub hover: Option<u64>,
    pub focus: Option<u64>,
    pub keyboard_focus: bool,
    pub pressed: Option<LeftAssetPress>,
}

impl LeftAssetsState {
    pub fn component_placement_captured(&self) -> bool {
        self.pressed
            .as_ref()
            .is_some_and(|press| press.component.is_some())
    }

    pub fn cancel_component_placement(&mut self) -> bool {
        if !self.component_placement_captured() {
            return false;
        }
        self.pressed = None;
        self.hover = None;
        true
    }

    pub fn blur(&mut self) -> bool {
        self.keyboard_focus = false;
        let changed = self.pressed.take().is_some() | self.hover.take().is_some();
        self.focus.take().is_some() || changed
    }
}
