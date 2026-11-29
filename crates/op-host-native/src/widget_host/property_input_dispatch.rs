//! Native property/modal dispatchers extracted from the main action match.

use super::super::WidgetHostNative;
use op_editor_core::PropertyFocus;
use op_editor_ui::widgets::property_panel_commit as commit;

impl WidgetHostNative {
    pub fn apply_workspace_property_tab(&mut self, backward: bool) -> bool {
        if op_editor_ui::widgets::property_panel_inner_shadow::tab(self, backward)
            || self.tab_primary_gradient(backward)
        {
            return true;
        }
        let Some(current) = commit::workspace_tab_anchor(&self.editor_state, &self.layout_scene)
        else {
            return false;
        };
        self.commit_property_focus_if_any();
        self.refresh_layout_scene();
        let rect = self.property_rect(self.last_viewport_w, self.last_viewport_h);
        commit::step_workspace_input(
            &mut self.editor_state,
            &self.layout_scene,
            rect,
            current,
            backward,
            self.now_ms,
        )
        .is_some()
    }

    /// Commit the floating image-fill editor's numeric draft before an action
    /// hides or replaces that editor. Keeping this guard here gives every
    /// close path the same focus/draft cleanup without disturbing unrelated
    /// property inputs.
    pub(in crate::widget_host) fn commit_image_tile_scale_focus_if_any(&mut self) -> bool {
        if self.editor_state.ui.property_focus != Some(PropertyFocus::ImageTileScale) {
            return false;
        }
        self.commit_property_focus_if_any();
        true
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
                if !self.collab_allows_document_mutation_from(
                    op_editor_core::CollabDocumentMutation::Unsupported(
                        op_editor_core::CollabUnsupportedFeature::ExternalAssets,
                    ),
                    op_editor_core::CollabEditSource::Import,
                ) {
                    return;
                }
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
                if !self.collab_allows_document_mutation_from(
                    op_editor_core::CollabDocumentMutation::Unsupported(
                        op_editor_core::CollabUnsupportedFeature::ExternalAssets,
                    ),
                    op_editor_core::CollabEditSource::Import,
                ) {
                    return;
                }
                self.editor_state.editor_ui.pending_file_action =
                    Some(FileAction::FinishFigmaImport(
                        op_editor_core::FigmaImportSelection::Page(index),
                    ));
                self.editor_state.editor_ui.figma_import_open = false;
                self.editor_state.editor_ui.figma_import_hover = None;
            }
            FigmaImportHit::ImportAll => {
                if !self.collab_allows_document_mutation_from(
                    op_editor_core::CollabDocumentMutation::Unsupported(
                        op_editor_core::CollabUnsupportedFeature::ExternalAssets,
                    ),
                    op_editor_core::CollabEditSource::Import,
                ) {
                    return;
                }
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

    pub(in crate::widget_host) fn activate_editor_file_choice(
        &mut self,
        choice: op_editor_ui::widgets::file_menu::FileMenuChoice,
    ) {
        use op_editor_core::CollabGateAction as Gate;
        use op_editor_ui::widgets::file_menu::FileMenuChoice as Choice;
        let action = match choice {
            Choice::NewFile | Choice::OpenFile | Choice::OpenRecent(_) => Gate::ReplaceDocument,
            Choice::Save => Gate::SaveShared,
            Choice::SaveAs => Gate::SaveFork,
            // Templates and the other local surfaces gate their actual document
            // replacement separately when the user commits to an operation.
            Choice::Home
            | Choice::NewFromTemplate
            | Choice::SaveAsTemplate
            | Choice::ExportImage
            | Choice::ExportAllFrames
            | Choice::ExportSlideshowHtml
            | Choice::ExportPptx
            | Choice::Share
            | Choice::LinkProjectAssets
            | Choice::ClearRecent => Gate::LocalUi,
        };
        if !self.collab_allows_user_action(action) {
            return;
        }
        let ui = &mut self.editor_state.editor_ui;
        match choice {
            Choice::NewFromTemplate => ui.open_scene_template_center(self.now_ms),
            Choice::SaveAsTemplate => {
                ui.scene_template_center.request_save_current();
            }
            _ => ui.pending_file_action = choice.file_action(),
        }
    }

    /// Export quick-menu press dispatcher. The row → `FileAction` walk is
    /// shared with the web host; only the blur / repaint tail is native.
    ///
    /// No collaboration gate: every row is a `CollabGateAction::LocalUi`
    /// export, exactly as the file-menu dispatcher classifies the same
    /// choices, and that action is admitted unconditionally.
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

    /// Commit a pending effect-parameter edit (Effects section's
    /// editable value box). Parses the shared draft and writes it
    /// via `SetEffectParam`; a non-numeric draft is discarded.
    pub(in crate::widget_host) fn commit_effect_param_focus_if_any(&mut self) {
        if self.editor_state.editor_ui.effect_param_focus.is_some()
            && !self.collab_allows_document_mutation(
                op_editor_core::CollabDocumentMutation::Unsupported(
                    op_editor_core::CollabUnsupportedFeature::Effects,
                ),
            )
        {
            if commit::discard_effect_param_focus(&mut self.editor_state) {
                self.mark_dirty();
            }
            return;
        }
        if commit::commit_effect_param_focus(&mut self.editor_state) {
            self.mark_dirty();
        }
    }

    pub(in crate::widget_host) fn commit_property_focus_if_any(&mut self) {
        // Commit any pending variable-row / effect-param edit first.
        self.commit_variables_panel_header_focus_if_any();
        self.commit_variable_row_focus_if_any();
        self.commit_effect_param_focus_if_any();
        if let Some(focus) = self.editor_state.ui.property_focus {
            if !self.collab_allows_document_mutation(focus.collab_document_mutation()) {
                if commit::discard_property_focus(&mut self.editor_state) {
                    self.mark_dirty();
                }
                return;
            }
        }
        if matches!(
            self.editor_state.ui.property_focus,
            Some(PropertyFocus::ShaderEffectSource(_))
        ) {
            use op_editor_ui::widgets::property_panel_inner_shadow as shader;
            if let Some(action) = shader::take_shader_effect_source_action(&mut self.editor_state) {
                shader::apply_shader_source_action(&mut self.editor_state, &action, self.now_ms);
            }
            self.mark_dirty();
            return;
        }
        if commit::commit_property_focus(&mut self.editor_state, validate_shader_source) {
            self.mark_dirty();
        }
    }
}

fn validate_shader_source(
    source: &str,
) -> Result<(), op_editor_ui::widgets::property_panel_shader_model::ShaderEditError> {
    use op_editor_ui::widgets::property_panel_shader_model::ShaderEditError;
    skia_safe::RuntimeEffect::make_for_shader(source, None)
        .map(|_| ())
        .map_err(ShaderEditError::Compile)
}
