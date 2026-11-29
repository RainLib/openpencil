//! The browser mounts the same detached Pen projection as desktop. Files,
//! source selection and the authoritative write receipt stay on the daemon.

use op_editor_core::editor_toast::EditorToastLevel;
use op_editor_core::editor_ui_state::left_assets::{
    LinkedLibraryPickRequest, LinkedLibraryPickScope,
};
use op_editor_ui::widgets::left_assets_panel::{self, locate_dialog};
use op_editor_ui::Point2D;
use op_pen_loader::payload::linked_pen::{
    linked_asset_libraries, LinkedPenCanvas, LinkedPenCanvasSnapshot, LinkedPenProjection,
    LinkedPenSavedRevision,
};

use super::WidgetHost;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WebPenSnapshot {
    pub binding_id: String,
    picker: bool,
    pending_save: bool,
    #[serde(default)]
    native_save: bool,
    canvas: Option<LinkedPenCanvasSnapshot>,
}

impl WebPenSnapshot {
    // Both the initial pull and picker reply use the same owned JSON decoder.
    // Keep the linked catalogue's typed visitor out of the HTTP callbacks.
    #[inline(never)]
    pub(crate) fn decode(value: serde_json::Value) -> Option<Self> {
        serde_json::from_value(value).ok()
    }
}

pub(super) struct WebPenBinding {
    scope: LinkedLibraryPickScope,
    binding_id: String,
    draft: Option<(LinkedPenCanvas, LinkedPenSavedRevision)>,
    native_save: bool,
    picker_busy: bool,
    unsupported_edit: bool,
}

impl WebPenBinding {
    pub(super) fn is_current(&self, epoch: u64, generation: u64) -> bool {
        self.scope.document_epoch == epoch && self.scope.generation == generation
    }

    pub(super) fn project(
        &self,
        state: &op_editor_core::EditorState,
    ) -> (Option<LinkedPenProjection>, bool) {
        self.draft
            .as_ref()
            .map_or((None, false), |(canvas, saved)| {
                canvas.project_state(state, saved)
            })
    }
}

impl WidgetHost {
    pub(crate) fn mount_web_pen(&mut self, snapshot: Option<WebPenSnapshot>) {
        if self.web_pen.is_none() && snapshot.is_none() {
            return;
        }
        let generation = self.editor_state.document_generation();
        self.web_pen = None;
        self.editor_state.editor_ui.left_assets.clear_linked();
        self.editor_state.set_linked_pen_pending_save(false);
        if let Some(snapshot) = snapshot {
            self.web_pen_picker_ticket = self.web_pen_picker_ticket.wrapping_add(1);
            let scope = LinkedLibraryPickScope {
                document_epoch: self.document_epoch,
                generation,
                ticket: self.web_pen_picker_ticket,
            };
            let native_save = snapshot.native_save || snapshot.canvas.is_some();
            let draft = match snapshot
                .canvas
                .map(LinkedPenCanvasSnapshot::mount)
                .transpose()
            {
                Ok(draft) => draft,
                Err(error) => {
                    self.note_web_pen(&format!("Could not mount the linked Pen canvas. {error}"));
                    None
                }
            };
            let assets = &mut self.editor_state.editor_ui.left_assets;
            if let Some((canvas, _)) = &draft {
                assets.bind_linked(
                    generation,
                    linked_asset_libraries(canvas.catalogue.libraries()),
                );
            }
            if snapshot.picker {
                assets.set_link_picker(Some(scope));
            }
            self.editor_state
                .set_linked_pen_pending_save(snapshot.pending_save);
            self.web_pen = Some(WebPenBinding {
                scope,
                binding_id: snapshot.binding_id,
                draft,
                native_save,
                picker_busy: false,
                unsupported_edit: false,
            });
        }
        self.scene_cache.invalidate();
        self.layout_transition = None;
        self.mark_dirty();
    }

    pub(super) fn web_pen_binding(&self) -> Option<&WebPenBinding> {
        self.web_pen.as_ref().filter(|bound| {
            bound.is_current(self.document_epoch, self.editor_state.document_generation())
        })
    }

    pub(crate) fn web_pen_binding_id(&self) -> Option<&str> {
        self.web_pen_binding()
            .map(|bound| bound.binding_id.as_str())
    }

    pub(crate) fn linked_pen_requires_native_save(&self) -> bool {
        self.web_pen_binding()
            .is_some_and(|bound| bound.native_save)
    }

    pub(crate) fn linked_pen_save_receipt(&self) -> Option<LinkedPenSavedRevision> {
        let (canvas, saved) = self.web_pen_binding()?.draft.as_ref()?;
        let revision = canvas
            .authored_revision(&self.editor_state.doc, saved)
            .ok()?;
        Some(revision.into_saved(saved))
    }

    pub(crate) fn acknowledge_linked_pen_save(&mut self, saved: LinkedPenSavedRevision) {
        if let Some((_, current)) = self.web_pen.as_mut().and_then(|bound| bound.draft.as_mut()) {
            *current = saved;
            self.editor_state.set_linked_pen_pending_save(false);
            self.scene_cache.invalidate();
        }
    }

    pub(super) fn note_linked_pen_projection(&mut self, unsupported: bool) {
        if let Some(bound) = self.web_pen.as_mut() {
            if !std::mem::replace(&mut bound.unsupported_edit, unsupported) && unsupported {
                self.note_web_pen("This change cannot be saved to the linked Pen file. The canvas shows the last saved revision.");
            }
        }
    }

    pub(crate) fn note_web_pen(&mut self, message: &str) {
        self.editor_state.editor_ui.show_toast(
            "leftAssets.linkedPenNotice",
            vec![("message".to_string(), message.to_owned())],
            EditorToastLevel::Warn,
            self.now_ms,
        );
        self.mark_dirty();
    }

    pub(crate) fn web_pen_picker_busy(&self) -> bool {
        self.web_pen_binding()
            .is_some_and(|bound| bound.picker_busy)
    }

    pub(crate) fn has_pending_web_pen_pick(&self) -> bool {
        self.editor_state.editor_ui.left_assets.link_pick_pending()
    }

    pub(crate) fn begin_web_pen_pick(&mut self) -> Option<LinkedLibraryPickRequest> {
        let request = self
            .editor_state
            .editor_ui
            .left_assets
            .take_link_pick_request()?;
        let bound = self.web_pen_binding()?;
        if bound.scope != request.scope()
            || bound.picker_busy
            || !left_assets_panel::linked_picker_surface_available(&self.editor_state, self.now_ms)
        {
            return None;
        }
        self.web_pen.as_mut()?.picker_busy = true;
        Some(request)
    }

    pub(crate) fn web_pen_pick_is_current(&self, request: &LinkedLibraryPickRequest) -> bool {
        self.web_pen_binding()
            .is_some_and(|bound| bound.scope == request.scope() && bound.picker_busy)
            && left_assets_panel::linked_picker_surface_available(&self.editor_state, self.now_ms)
    }

    pub(crate) fn finish_web_pen_pick(&mut self, request: &LinkedLibraryPickRequest) {
        if let Some(bound) = self
            .web_pen
            .as_mut()
            .filter(|bound| bound.scope == request.scope())
        {
            bound.picker_busy = false;
        }
    }

    pub(crate) fn locate_library_owns_input(&self) -> bool {
        locate_dialog::open(&self.editor_state)
            || self
                .editor_state
                .editor_ui
                .left_assets
                .locate_pick_pending()
    }

    pub(super) fn press_locate_library(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let handled = locate_dialog::press(
            &mut self.editor_state,
            self.document_epoch,
            self.now_ms,
            w,
            h,
            Point2D::new(x, y),
        );
        if handled {
            self.mark_dirty();
        }
        handled || self.locate_library_owns_input()
    }

    pub(super) fn release_locate_library(&mut self) -> bool {
        let handled =
            locate_dialog::release(&mut self.editor_state, self.document_epoch, self.now_ms);
        if handled {
            self.mark_dirty();
        }
        handled || self.locate_library_owns_input()
    }

    pub(super) fn hover_locate_library(&mut self, point: Point2D) -> Option<bool> {
        let changed = locate_dialog::hover(
            &mut self.editor_state,
            self.document_epoch,
            self.now_ms,
            self.last_viewport_w,
            self.last_viewport_h,
            point,
        );
        if changed == Some(true) {
            self.mark_dirty();
        }
        changed.or_else(|| self.locate_library_owns_input().then_some(false))
    }
}

#[cfg(test)]
#[path = "linked_pen_tests.rs"]
mod tests;
