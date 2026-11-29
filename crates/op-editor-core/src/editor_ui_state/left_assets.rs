//! Transient input for Components and Libraries. Never saved with the document.

use jian_core::{scroll::ScrollState, text_input::TextInputState};

use super::slides_panel_state::SlidesReorderScope;
use crate::{render_backend::Point2D, NodeId};

#[derive(Debug, Clone)]
pub struct LeftAssetPress {
    pub row: u64,
    /// Never replay a row from a different document, revision or page.
    pub scope: SlidesReorderScope,
    /// Only authored component origins arm placement. The Libraries list does not.
    pub component: Option<ComponentPlacement>,
}

/// Distinguish a local layer ID from a qualified external name, even when an
/// authored local ID contains a colon.
#[derive(Debug, Clone)]
pub enum ComponentOrigin {
    Document(NodeId),
    #[cfg(not(target_arch = "wasm32"))]
    Linked(String),
}

impl ComponentOrigin {
    pub fn is_available(&self, state: &crate::EditorState) -> bool {
        match self {
            Self::Document(id) => state.components.is_document_backed(id),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Linked(target) => state
                .editor_ui
                .left_assets
                .linked_component(state.document_generation(), target)
                .is_some(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct LinkedAssetLibrary {
    pub alias: String,
    pub relative_uri: String,
    pub available: bool,
    pub components: Vec<LinkedAssetComponent>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct LinkedAssetComponent {
    pub target: String,
    pub name: String,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct ComponentPlacement {
    pub origin: ComponentOrigin,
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
    /// Bound by the filesystem host, not serialized or placed in undo history.
    #[cfg(not(target_arch = "wasm32"))]
    linked: Option<(u64, std::sync::Arc<[LinkedAssetLibrary]>)>,
}

impl LeftAssetsState {
    pub fn activate_scope(&mut self, generation: u64) {
        if self.scope != Some(generation) {
            #[cfg(not(target_arch = "wasm32"))]
            let linked = self.linked.take().filter(|(owner, _)| *owner == generation);
            *self = Self {
                scope: Some(generation),
                #[cfg(not(target_arch = "wasm32"))]
                linked,
                ..Self::default()
            };
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind_linked(&mut self, generation: u64, libraries: Vec<LinkedAssetLibrary>) {
        self.blur();
        self.linked = Some((generation, libraries.into()));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear_linked(&mut self) {
        self.linked = None;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn linked_libraries(&self, generation: u64) -> &[LinkedAssetLibrary] {
        self.linked
            .as_ref()
            .filter(|(owner, _)| *owner == generation)
            .map_or(&[], |(_, libraries)| libraries)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn linked_component(&self, generation: u64, target: &str) -> Option<&LinkedAssetComponent> {
        self.linked_libraries(generation)
            .iter()
            .filter(|library| library.available)
            .flat_map(|library| &library.components)
            .find(|component| component.target == target)
    }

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
