//! Platform hooks for the shared editor navigation.

use super::WidgetHostNative;
use op_editor_core::editor_ui_state::editor_menus::{
    CopyAsFormat, PendingLayerPngCopy, PendingLayerTextCopy,
};
use op_editor_core::NodeId;
use op_editor_ui::layout_scene::LayoutScene;

#[path = "desktop_commands.rs"]
mod desktop_commands;

impl WidgetHostNative {
    pub(super) fn activate_top_bar_play(&mut self) -> bool {
        self.toggle_preview_with_cached_viewport()
    }

    pub(super) fn deliver_layer_copy_text(&mut self, format: CopyAsFormat, text: String) {
        self.editor_state
            .editor_ui
            .editor_menus
            .pending_layer_text_copy = Some(PendingLayerTextCopy {
            format,
            text,
            epoch: self.document_epoch(),
        });
    }

    pub fn pending_layer_text_copy(&self) -> Option<&str> {
        let request = self
            .editor_state
            .editor_ui
            .editor_menus
            .pending_layer_text_copy
            .as_ref()?;
        (request.epoch == self.document_epoch()).then_some(request.text.as_str())
    }

    /// Keep the format and its bytes together without tagging unrelated chat,
    /// Code, or Preview copy requests.
    pub fn take_layer_text_copy(&mut self) -> Option<(CopyAsFormat, String)> {
        let request = self
            .editor_state
            .editor_ui
            .editor_menus
            .pending_layer_text_copy
            .take()?;
        (request.epoch == self.document_epoch()).then_some((request.format, request.text))
    }

    /// Acknowledge the adapter's actual platform result, not the host queue.
    pub fn finish_layer_clipboard_write(&mut self, format: CopyAsFormat, written: bool, now: u64) {
        if written {
            let ui = &mut self.editor_state.editor_ui;
            ui.editor_menus
                .copy_feedback
                .confirm(format, now, ui.reduced_motion);
            self.mark_dirty();
        }
    }

    pub(super) fn deliver_layer_copy_png(&mut self, id: NodeId) {
        self.editor_state
            .editor_ui
            .editor_menus
            .pending_layer_png_copy = Some(PendingLayerPngCopy {
            id,
            epoch: self.document_epoch(),
            revision: self.editor_state.document_revision(),
            page: self.editor_state.ui.active_page_index,
        });
    }

    /// Drain the intent only for the same live page and revision.
    pub fn take_layer_png_copy(&mut self) -> Option<(NodeId, LayoutScene)> {
        let state = &mut self.editor_state;
        let request = state.editor_ui.editor_menus.pending_layer_png_copy.take()?;
        if request.epoch != self.document_epoch()
            || request.revision != self.editor_state.document_revision()
            || request.page != self.editor_state.ui.active_page_index
            || self.editor_state.selection_count() != 1
            || !self.editor_state.is_selected(&request.id)
        {
            return None;
        }
        let scene =
            op_pen_loader::editor_state_to_active_page_export_layout_scene(&self.editor_state);
        Some((request.id, scene))
    }

    pub(in crate::widget_host) fn paint_inspector_disclosure(
        &self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        width: f32,
    ) {
        op_editor_ui::widgets::editor_panel_chrome::paint_inspector_button(
            backend,
            &self.editor_state,
            width,
            self.last_viewport_h,
        );
    }

    pub(in crate::widget_host) fn paint_editor_navigation(
        &mut self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        width: f32,
        height: f32,
    ) {
        op_editor_ui::widgets::editor_navigation::paint(
            backend,
            &mut self.editor_state,
            &self.layout_scene,
            width,
            height,
            self.now_ms,
        );
    }
}

op_editor_ui::impl_professional_editor_host!(WidgetHostNative);
op_editor_ui::impl_rail_menu_pointer!(WidgetHostNative);
