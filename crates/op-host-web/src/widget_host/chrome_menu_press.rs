//! TopBar chrome-overlay press dispatch for the web `WidgetHost` —
//! file-menu dropdown, export dialog, and Figma-import modal.
//! Mirrors the native host's dispatchers in
//! `widget_host/property_dispatch.rs`. File / export actions raise
//! the same `pending_file_action` flags the native host does; their
//! consumers are the browser's existing file and export bridges.

use super::WidgetHost;

impl WidgetHost {
    pub(in crate::widget_host) fn activate_editor_file_choice(
        &mut self,
        choice: op_editor_ui::widgets::file_menu::FileMenuChoice,
    ) {
        use op_editor_ui::widgets::file_menu::FileMenuChoice as Choice;
        if self.editor_state.is_bundled_library() && choice != Choice::SaveAs {
            self.editor_state
                .notify_document_rejection(op_editor_core::CollabGateReason::ReadOnly, self.now_ms);
            self.mark_dirty();
            return;
        }
        let ui = &mut self.editor_state.editor_ui;
        match choice {
            Choice::Product(action) => {
                if let (Some(url), Some(window)) = (action.activate(ui), web_sys::window()) {
                    let _ = window.open_with_url_and_target_and_features(
                        url,
                        "_blank",
                        "noopener,noreferrer",
                    );
                }
            }
            Choice::NewFromTemplate => ui.open_scene_template_center(self.now_ms),
            Choice::SaveAsTemplate => {}
            _ => ui.pending_file_action = choice.file_action(),
        }
    }

    /// Export quick-menu press dispatcher. The row → `FileAction` walk is
    /// shared with the native host; only the blur / repaint tail is web's.
    ///
    /// Rows the browser cannot serve never reach here: their capability
    /// flags stay `false`, so `export_menu_rows` leaves them out of the
    /// menu exactly as it leaves them out of the File menu.
    pub(in crate::widget_host) fn dispatch_export_quick_menu_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
    ) {
        use op_editor_ui::widgets::press_flow::{self, ExportQuickMenuPress};
        self.refresh_layout_scene();
        let panel_rect = self.export_quick_menu_rect(viewport_width);
        match press_flow::press_export_quick_menu(
            &mut self.editor_state,
            panel_rect,
            op_editor_ui::Point2D::new(x, y),
        ) {
            ExportQuickMenuPress::Swallow => {}
            ExportQuickMenuPress::Applied => self.mark_dirty(),
            ExportQuickMenuPress::Outside => {
                // Silent outside-close is a blank press — blur inputs too.
                self.blur_text_inputs_on_blank_press();
                op_editor_core::host_press_transitions::close_export_quick_menu(
                    &mut self.editor_state.editor_ui,
                );
                self.mark_dirty();
            }
        }
    }

    /// Figma-import-modal press dispatcher.
    pub(in crate::widget_host) fn dispatch_figma_import_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        use op_editor_core::editor_ui_state::FileAction;
        use op_editor_ui::widgets::figma_import::{FigmaImportHit, FigmaImportModal};
        let modal = FigmaImportModal::for_editor(&self.editor_state);
        let panel_rect = modal.rect(viewport_w, viewport_h);
        let hit = modal.hit_test(panel_rect, op_editor_ui::Point2D::new(x, y));
        self.editor_state.editor_ui.pressed_button =
            op_editor_ui::widgets::editor_state_ext::figma_import_button(hit)
                .map(op_editor_core::ButtonPressTarget::FigmaImport);
        match hit {
            FigmaImportHit::Close => {
                if modal.page_selection_active() {
                    self.editor_state.editor_ui.pending_file_action = Some(
                        FileAction::FinishFigmaImport(op_editor_core::FigmaImportSelection::Cancel),
                    );
                }
                self.editor_state.editor_ui.figma_import_open = false;
                self.editor_state.editor_ui.figma_import_hover = None;
            }
            FigmaImportHit::Outside => {
                // Outside click — blank press: dismiss + blur inputs.
                self.blur_text_inputs_on_blank_press();
                if modal.page_selection_active() {
                    self.editor_state.editor_ui.pending_file_action = Some(
                        FileAction::FinishFigmaImport(op_editor_core::FigmaImportSelection::Cancel),
                    );
                }
                self.editor_state.editor_ui.figma_import_open = false;
                self.editor_state.editor_ui.figma_import_hover = None;
            }
            FigmaImportHit::DropZone => {
                // The file picker is a host-level service web lacks —
                // raise the same pending flag as native, for whichever
                // source the modal is showing.
                use op_editor_core::figma_import_state::ImportSource;
                self.editor_state.editor_ui.pending_file_action =
                    Some(match self.editor_state.editor_ui.import_source {
                        ImportSource::Figma => FileAction::ImportFigma,
                        ImportSource::Html => FileAction::ImportHtml,
                    });
                self.editor_state.editor_ui.figma_import_open = false;
                self.editor_state.editor_ui.figma_import_hover = None;
            }
            FigmaImportHit::Page(index) => {
                self.editor_state.editor_ui.pending_file_action =
                    Some(FileAction::FinishFigmaImport(
                        op_editor_core::FigmaImportSelection::Page(index),
                    ));
                self.editor_state.editor_ui.figma_import_open = false;
                self.editor_state.editor_ui.figma_import_hover = None;
            }
            FigmaImportHit::ImportAll => {
                self.editor_state.editor_ui.pending_file_action = Some(
                    FileAction::FinishFigmaImport(op_editor_core::FigmaImportSelection::All),
                );
                self.editor_state.editor_ui.figma_import_open = false;
                self.editor_state.editor_ui.figma_import_hover = None;
            }
            FigmaImportHit::Inside => {
                // Blank press on modal chrome — blur chrome inputs.
                self.blur_text_inputs_on_blank_press();
            }
        }
        self.mark_dirty();
    }
}
