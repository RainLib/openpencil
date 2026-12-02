use super::WidgetHost;
use op_editor_core::PropertyFocus;
use op_editor_ui::widgets::PropertyPanel;
use op_editor_ui::{Point2D, Rect};

impl WidgetHost {
    pub(in crate::widget_host) fn focus_property_input_from_press(
        &mut self,
        focus: PropertyFocus,
        property_rect: Rect,
        point: Point2D,
    ) -> bool {
        if self.editor_state.is_bundled_library() {
            self.editor_state
                .notify_document_rejection(op_editor_core::CollabGateReason::ReadOnly, self.now_ms);
            self.mark_dirty();
            return true;
        }
        self.commit_property_focus_if_any();
        // The previous property commit may have changed the selected node's
        // resolved Fill/Hug size. Refresh before taking the next input seed.
        self.refresh_layout_scene();
        let (focus, initial) = if let Some(panel) =
            PropertyPanel::for_selection_with_scene(&self.editor_state, &self.layout_scene)
        {
            let focus = panel.hit_test(property_rect, point).unwrap_or(focus);
            (
                focus,
                super::property_dispatch::property_focus_initial(focus, &panel),
            )
        } else {
            (focus, String::new())
        };
        #[cfg(target_arch = "wasm32")]
        if matches!(focus, PropertyFocus::ShaderSource(_)) {
            self.prepare_shader_source_compiler();
        }
        op_editor_ui::widgets::property_panel_commit::seed_workspace_input(
            &mut self.editor_state,
            focus,
            initial,
            self.now_ms,
        );
        self.mark_dirty();
        true
    }
}
