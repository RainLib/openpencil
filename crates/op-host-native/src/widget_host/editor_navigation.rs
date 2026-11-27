//! Platform hooks for the shared editor navigation.

use super::WidgetHostNative;

impl WidgetHostNative {
    pub(super) fn deliver_layer_copy_text(&mut self, text: String) {
        self.editor_state.chat.queue_copy_text(text);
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
