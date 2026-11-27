//! Shape-picker dropdown press dispatch — a thin wrapper over the
//! host-shared `op_editor_ui::widgets::press_flow::press_shape_picker`
//! (mirror of the native host's `widget_host/shape_picker_press.rs`).

use op_editor_core::host_press_transitions as core_press;
use op_editor_ui::widgets::press_flow::ShapePickerPress;

use super::WidgetHost;

impl WidgetHost {
    pub(in crate::widget_host) fn finish_shape_picker_press(
        &mut self,
        action: ShapePickerPress,
    ) -> bool {
        match action {
            ShapePickerPress::SetTool(tool) => self.apply_set_tool(tool),
            ShapePickerPress::Close => {}
            ShapePickerPress::Swallow => return true,
            ShapePickerPress::Outside => {
                // Miss — the dismissing click is a blank press.
                self.blur_text_inputs_on_blank_press();
                use op_editor_core::editor_ui_state::editor_menus::{dismiss, MenuKind};
                if dismiss(
                    &mut self.editor_state.editor_ui,
                    MenuKind::Primitives,
                    false,
                    self.now_ms,
                ) {
                    self.mark_dirty();
                    return true;
                }
            }
        }
        core_press::close_shape_picker(&mut self.editor_state.editor_ui);
        self.mark_dirty();
        true
    }
}
