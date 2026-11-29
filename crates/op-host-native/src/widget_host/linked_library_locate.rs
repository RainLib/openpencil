//! Native input capture and stale-capability handling for the Locate dialog.

use super::WidgetHostNative;
use op_editor_ui::widgets::left_assets_panel::locate_dialog;
use op_editor_ui::Point2D;

impl WidgetHostNative {
    /// The queued confirmation still owns input until the chooser is dispatched.
    pub fn linked_library_locate_owns_input(&self) -> bool {
        locate_dialog::open(&self.editor_state)
            || self
                .editor_state
                .editor_ui
                .left_assets
                .locate_pick_pending()
    }

    pub fn linked_library_locate_captured(&self) -> bool {
        self.editor_state
            .editor_ui
            .left_assets
            .locate_release_captured
    }

    pub(in crate::widget_host) fn locate_dialog_press(&mut self, point: Point2D) -> bool {
        let epoch = self.document_epoch();
        let handled = locate_dialog::press(
            &mut self.editor_state,
            epoch,
            self.now_ms,
            self.last_viewport_w,
            self.last_viewport_h,
            point,
        );
        if handled {
            self.mark_dirty();
        }
        handled || self.linked_library_locate_owns_input()
    }

    pub(in crate::widget_host) fn locate_dialog_hover(&mut self, point: Point2D) -> Option<bool> {
        let epoch = self.document_epoch();
        let changed = locate_dialog::hover(
            &mut self.editor_state,
            epoch,
            self.now_ms,
            self.last_viewport_w,
            self.last_viewport_h,
            point,
        );
        if changed == Some(true) {
            self.mark_dirty();
        }
        changed.or_else(|| self.linked_library_locate_owns_input().then_some(false))
    }

    pub(in crate::widget_host) fn locate_dialog_release(&mut self) -> bool {
        let epoch = self.document_epoch();
        let handled = locate_dialog::release(&mut self.editor_state, epoch, self.now_ms);
        if handled {
            self.mark_dirty();
        }
        handled || self.linked_library_locate_owns_input()
    }
}
