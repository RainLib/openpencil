//! The tab strip belongs to the window. Pointer capture and the reorder
//! ledger survive the intentional document swap caused by a tab press.

use super::{DesktopApp, DocumentTabId, FileAction};
use op_editor_ui::widgets::{editor_workspace::top_bar_rect, TopBar, TopBarHit};
use op_editor_ui::Point2D;

impl DesktopApp {
    pub(super) fn reveal_document_tab(&mut self, id: DocumentTabId) {
        let bar = TopBar::for_editor(self.host.editor_state());
        if let Some(offset) = bar.document_tab_scroll_target(top_bar_rect(self.viewport_width), id)
        {
            self.host.editor_state_mut().editor_ui.document_tab_scroll_x = offset;
        }
    }

    pub(crate) fn arm_pressed_document_tab(&mut self) {
        // Only the actual host press may admit a drag. Tabs behind a modal
        // don't queue ActivateDocumentTab and must not arm a gesture.
        self.cancel_document_tab_drag();
        let state = self.host.editor_state();
        if let Some(FileAction::ActivateDocumentTab(id)) = state.editor_ui.pending_file_action {
            let bar = TopBar::for_editor(state);
            let top = top_bar_rect(self.viewport_width);
            let point = Point2D::new(self.cursor_x, self.cursor_y);
            if bar.hit_test(top, point) == Some(TopBarHit::ActivateDocumentTab(id)) {
                self.document_tabs.drag = bar.begin_document_tab_drag(top, id, point.x);
            }
        }
    }

    pub(crate) fn drag_document_tab(&mut self, x: f32) -> Option<bool> {
        let gesture = self.document_tabs.drag.as_mut()?;
        if !gesture.matches(self.document_tabs.slots.iter().map(|slot| slot.id)) {
            return Some(self.cancel_document_tab_drag());
        }
        let bar = TopBar::for_editor(self.host.editor_state());
        let scroll = bar.document_tab_scroll_offset(top_bar_rect(self.viewport_width))?;
        let Some(preview) = gesture.update(x, scroll) else {
            return Some(false);
        };
        if Some(preview.id) != self.document_tabs.active {
            // A cancelled switch or an unrelated keyboard activation must
            // not reorder a tab whose press did not activate it.
            return Some(self.cancel_document_tab_drag());
        }
        let value = &mut self.host.editor_state_mut().editor_ui.document_tab_drag;
        let changed = *value != Some(preview);
        *value = Some(preview);
        Some(changed)
    }

    pub(crate) fn release_document_tab_drag(&mut self) -> bool {
        let gesture = self.document_tabs.drag.take();
        let preview = self
            .host
            .editor_state_mut()
            .editor_ui
            .document_tab_drag
            .take();
        let Some((gesture, preview)) = gesture.zip(preview) else {
            return false;
        };
        let slots = &mut self.document_tabs.slots;
        if gesture.matches(slots.iter().map(|slot| slot.id))
            && Some(preview.id) == self.document_tabs.active
        {
            if let Some(from) = slots.iter().position(|slot| slot.id == preview.id) {
                let to = preview.target_index.min(slots.len() - 1);
                if from != to {
                    let moved = slots.remove(from);
                    slots.insert(to, moved);
                    self.sync_document_tab_view();
                    self.reveal_document_tab(preview.id);
                }
            }
        }
        true
    }

    pub(crate) fn cancel_document_tab_drag(&mut self) -> bool {
        let armed = self.document_tabs.drag.take().is_some();
        let moving = self
            .host
            .editor_state_mut()
            .editor_ui
            .document_tab_drag
            .take()
            .is_some();
        if moving {
            if let Some(window) = self.window.as_ref() {
                window.set_cursor(winit::window::CursorIcon::Default);
            }
        }
        armed || moving
    }

    fn document_strip_owns_pointer(&self) -> bool {
        let ui = &self.host.editor_state().editor_ui;
        ui.document_tabs.is_some()
            && !self.host.preview_active()
            && !self.host.workspace_visible()
            && !self.host.linked_library_locate_owns_input()
            && !ui.agent_settings_open
            && !ui.export_dialog_open
            && !ui.missing_fonts_modal_open
            && !ui.file_menu_open
            && !ui.scene_template_center.open
    }

    pub(crate) fn scroll_document_tab_strip(&mut self, dx: f32, dy: f32) -> bool {
        if !self.document_strip_owns_pointer() {
            return false;
        }
        let bar = TopBar::for_editor(self.host.editor_state());
        let top = top_bar_rect(self.viewport_width);
        let point = Point2D::new(self.cursor_x, self.cursor_y);
        let delta = if dx.abs() > dy.abs() { -dx } else { -dy };
        let Some(offset) = bar.scroll_document_tabs(top, point, delta) else {
            return false;
        };
        self.host.editor_state_mut().editor_ui.document_tab_scroll_x = offset;
        if self.drag_document_tab(point.x).is_none() {
            self.host.refresh_top_bar_button_hover(top, Some(point));
        }
        true
    }

    fn tab_under_pointer(&self) -> Option<DocumentTabId> {
        if !self.document_strip_owns_pointer() {
            return None;
        }
        let bar = TopBar::for_editor(self.host.editor_state());
        let point = Point2D::new(self.cursor_x, self.cursor_y);
        match bar.hit_test(top_bar_rect(self.viewport_width), point) {
            Some(TopBarHit::ActivateDocumentTab(id) | TopBarHit::CloseDocumentTab(id)) => Some(id),
            _ => None,
        }
    }

    pub(crate) fn arm_middle_document_tab(&mut self) -> bool {
        self.document_tabs.middle_pressed = self.tab_under_pointer();
        self.document_tabs.middle_pressed.is_some()
    }

    pub(crate) fn release_middle_document_tab(&mut self) -> bool {
        let Some(id) = self.document_tabs.middle_pressed.take() else {
            return false;
        };
        if self.tab_under_pointer() == Some(id) {
            self.dispatch_document_tab_action(FileAction::CloseDocumentTab(id));
        }
        true
    }

    pub(crate) fn cancel_document_strip_pointer(&mut self) -> bool {
        self.document_tabs.middle_pressed = None;
        self.cancel_document_tab_drag()
    }
}
