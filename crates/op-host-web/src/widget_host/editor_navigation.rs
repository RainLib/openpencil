//! Platform hooks for the shared editor navigation.

use super::WidgetHost;
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;

op_editor_ui::impl_professional_editor_host!(WidgetHost);
op_editor_ui::impl_rail_menu_pointer!(WidgetHost);

impl WidgetHost {
    pub(super) fn deliver_layer_copy_text(&mut self, text: String) {
        self.host_copy_text(&text);
    }

    #[cfg(feature = "canvaskit")]
    pub(crate) fn command_palette_frame_pending(&self) -> bool {
        op_editor_ui::widgets::editor_navigation::next_frame(&self.editor_state, self.now_ms)
            .is_some()
    }

    #[cfg(feature = "canvaskit")]
    pub(crate) fn toggle_preview_shortcut(&mut self) -> bool {
        let (w, h) = (self.last_viewport_w, self.last_viewport_h);
        if self.is_preview_active() {
            self.exit_preview(w, h);
            return true;
        }
        if self.input_active()
            || !op_editor_ui::widgets::editor_navigation::available(&self.editor_state)
        {
            return false;
        }
        let ck = self.op_ck.clone();
        self.enter_preview_from_browser(w, h, ck.as_ref());
        true
    }

    #[cfg(feature = "canvaskit")]
    pub(crate) fn apply_editor_navigation_key(
        &mut self,
        key: &str,
        code: &str,
        value: Option<&str>,
        modifiers: (bool, bool, bool),
        dom_text: bool,
    ) -> Option<bool> {
        NavigationHost::apply_editor_navigation_key(self, key, code, value, modifiers, dom_text)
    }
}
