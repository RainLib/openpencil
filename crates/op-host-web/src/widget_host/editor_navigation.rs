//! Platform hooks for the shared editor navigation.

use super::WidgetHost;
use op_editor_core::editor_ui_state::editor_menus::CopyAsFormat;
use op_editor_ui::widgets::editor_navigation_host::NavigationHost;

op_editor_ui::impl_professional_editor_host!(WidgetHost);
op_editor_ui::impl_rail_menu_pointer!(WidgetHost);

impl WidgetHost {
    pub(super) fn activate_top_bar_play(&mut self) -> bool {
        #[cfg(feature = "canvaskit")]
        return self.toggle_preview_shortcut();
        #[cfg(not(feature = "canvaskit"))]
        false
    }

    pub(super) fn deliver_layer_copy_text(&mut self, format: CopyAsFormat, text: String) {
        #[cfg(feature = "canvaskit")]
        {
            use crate::{layer_copy_feedback as feedback, web_clipboard};
            if self.editor_state.editor_ui.embed == op_editor_core::EmbedHost::VsCode {
                // Preserve the extension relay. Posting a message is not a
                // clipboard receipt, so the unacknowledged path never toasts.
                web_clipboard::post_copy_to_parent(&text);
            }
            if !text.is_empty() {
                match feedback::write_text(&text) {
                    Ok(write) => feedback::watch(
                        write,
                        self.layer_copy_receipt.clone(),
                        self.document_epoch(),
                        format,
                    ),
                    Err(cause) => feedback::failure(&cause),
                }
            }
        }
        #[cfg(not(feature = "canvaskit"))]
        {
            let _ = format;
            self.host_copy_text(&text);
        }
    }

    pub(super) fn deliver_layer_copy_png(&mut self, id: op_editor_core::NodeId) {
        if self.editor_state.is_bundled_library() {
            return;
        }
        #[cfg(feature = "canvaskit")]
        match crate::layer_png_clipboard::write(&self.editor_state, &id) {
            Ok(write) => crate::layer_copy_feedback::watch(
                write,
                self.layer_copy_receipt.clone(),
                self.document_epoch(),
                CopyAsFormat::Png,
            ),
            Err(cause) => {
                crate::layer_copy_feedback::failure(&cause);
                self.editor_state.editor_ui.show_toast(
                    "dialog.exportErrorTitle",
                    Vec::new(),
                    op_editor_core::editor_toast::EditorToastLevel::Warn,
                    self.now_ms,
                );
            }
        }
        #[cfg(not(feature = "canvaskit"))]
        let _ = id;
    }

    #[cfg(feature = "canvaskit")]
    pub(crate) fn schedule_layer_copy_feedback(&self) {
        let ui = &self.editor_state.editor_ui;
        self.layer_copy_wake.schedule(
            self.now_ms,
            ui.editor_menus
                .copy_feedback
                .deadline(self.now_ms, ui.reduced_motion),
        );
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
