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

/// A host-issued capability for one saved native consumer and its AX node.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LinkedLibraryPickScope {
    pub document_epoch: u64,
    pub generation: u64,
    pub ticket: u64,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MissingLinkedLibrary {
    pub scope: LinkedLibraryPickScope,
    pub alias: String,
    pub relative_uri: String,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkedLibraryPickRequest {
    Add(LinkedLibraryPickScope),
    Locate(MissingLinkedLibrary),
}

#[cfg(not(target_arch = "wasm32"))]
impl LinkedLibraryPickRequest {
    pub fn scope(&self) -> LinkedLibraryPickScope {
        match self {
            Self::Add(scope) => *scope,
            Self::Locate(library) => library.scope,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocateControl {
    Close,
    Cancel,
    Locate,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocateHit {
    Button(LocateControl),
    Body,
    Backdrop,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct LocateLibraryDialog {
    pub library: MissingLinkedLibrary,
    pub serial: u64,
    pub focus: LocateControl,
    pub hover: Option<LocateHit>,
    pub pressed: Option<LocateHit>,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn linked_library_pick_allowed(state: &crate::EditorState) -> bool {
    use crate::{
        CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUiAction,
        CollabUnsupportedFeature,
    };

    let collab = &state.editor_ui.collab;
    !matches!(
        collab.pending_action.as_ref(),
        Some(
            CollabUiAction::Start
                | CollabUiAction::StartLan
                | CollabUiAction::JoinDiscovered { .. }
                | CollabUiAction::JoinAddress { .. }
                | CollabUiAction::Retry
        )
    ) && collab
        .gate(
            CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                CollabUnsupportedFeature::ExternalAssets,
            )),
            CollabEditSource::Import,
        )
        .is_ok()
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
    #[cfg(not(target_arch = "wasm32"))]
    link_picker: Option<LinkedLibraryPickScope>,
    #[cfg(not(target_arch = "wasm32"))]
    link_pick_request: Option<LinkedLibraryPickRequest>,
    #[cfg(not(target_arch = "wasm32"))]
    pub locate_library: Option<LocateLibraryDialog>,
    #[cfg(not(target_arch = "wasm32"))]
    pub locate_release_captured: bool,
    #[cfg(not(target_arch = "wasm32"))]
    next_locate_serial: u64,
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
                #[cfg(not(target_arch = "wasm32"))]
                link_picker: self.link_picker(generation),
                ..Self::default()
            };
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind_linked(&mut self, generation: u64, libraries: Vec<LinkedAssetLibrary>) {
        let focus = self
            .link_picker(generation)
            .and(self.focus.filter(|id| Self::is_link_picker_id(*id)));
        let keyboard = self.keyboard_focus;
        self.dismiss_locate_library();
        self.link_pick_request = None;
        self.blur();
        if focus.is_some() {
            self.focus = focus;
            self.keyboard_focus = keyboard;
        }
        self.linked = Some((generation, libraries.into()));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear_linked(&mut self) {
        self.linked = None;
        self.set_link_picker(None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_link_picker(&mut self, scope: Option<LinkedLibraryPickScope>) -> bool {
        if self.link_picker == scope {
            return false;
        }
        self.link_picker = scope;
        self.dismiss_locate_library();
        self.link_pick_request = None;
        if self.focus.is_some_and(Self::is_link_picker_id) {
            self.focus = None;
            self.keyboard_focus = false;
        }
        if self.hover.is_some_and(Self::is_link_picker_id) {
            self.hover = None;
        }
        if self
            .pressed
            .as_ref()
            .is_some_and(|press| Self::is_link_picker_id(press.row))
        {
            self.pressed = None;
        }
        true
    }

    // The widget supplies the upper namespace. Bits 46 and 47 belong to other rows.
    #[cfg(not(target_arch = "wasm32"))]
    pub const LINK_PICKER_ROW_BIT: u64 = 1 << 45;

    #[cfg(not(target_arch = "wasm32"))]
    pub const LOCATE_LIBRARY_ROW_BIT: u64 = 1 << 44;

    #[cfg(not(target_arch = "wasm32"))]
    fn is_link_picker_id(id: u64) -> bool {
        matches!(
            id & (0b1111 << 44),
            Self::LINK_PICKER_ROW_BIT | Self::LOCATE_LIBRARY_ROW_BIT
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn link_picker(&self, generation: u64) -> Option<LinkedLibraryPickScope> {
        self.link_picker
            .filter(|scope| scope.generation == generation)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn request_link_pick(&mut self, scope: LinkedLibraryPickScope) {
        if self.link_picker == Some(scope) && self.locate_library.is_none() {
            self.link_pick_request = Some(LinkedLibraryPickRequest::Add(scope));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_link_pick_request(&mut self) -> Option<LinkedLibraryPickRequest> {
        self.link_pick_request.take()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn locate_pick_pending(&self) -> bool {
        matches!(
            self.link_pick_request,
            Some(LinkedLibraryPickRequest::Locate(_))
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_missing_library(&self, library: &MissingLinkedLibrary) -> bool {
        self.link_picker == Some(library.scope)
            && self
                .linked_libraries(library.scope.generation)
                .iter()
                .any(|row| {
                    !row.available
                        && row.alias == library.alias
                        && row.relative_uri == library.relative_uri
                })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_locate_library(&mut self, library: MissingLinkedLibrary) {
        if self.locate_library.is_some() || !self.is_missing_library(&library) {
            return;
        }
        self.link_pick_request = None;
        self.next_locate_serial = self.next_locate_serial.wrapping_add(1);
        self.locate_library = Some(LocateLibraryDialog {
            library,
            serial: self.next_locate_serial,
            focus: LocateControl::Cancel,
            hover: None,
            pressed: None,
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn dismiss_locate_library(&mut self) -> bool {
        self.locate_library.take().is_some()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn confirm_locate_library(&mut self) {
        // The confirmation must already be closed when the window runner
        // opens the OS picker, including the picker-cancel case.
        if let Some(dialog) = self.locate_library.take() {
            if self.is_missing_library(&dialog.library) {
                self.link_pick_request = Some(LinkedLibraryPickRequest::Locate(dialog.library));
            }
        }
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
