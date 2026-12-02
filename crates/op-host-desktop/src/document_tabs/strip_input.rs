//! The tab strip belongs to the window. Pointer capture and the reorder
//! ledger survive the intentional document swap caused by a tab press.

use super::{strip_motion::TabStripInteraction, DesktopApp, DocumentTabId, FileAction};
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
        // don't queue ActivateDocumentTab. A press during a settle can
        // activate a real tab, but cannot start a second drag.
        self.cancel_document_tab_drag();
        if self.document_tabs.interaction.is_some() {
            return;
        }
        let state = self.host.editor_state();
        if let Some(FileAction::ActivateDocumentTab(id)) = state.editor_ui.pending_file_action {
            let bar = TopBar::for_editor(state);
            let top = top_bar_rect(self.viewport_width);
            let point = Point2D::new(self.cursor_x, self.cursor_y);
            if bar.hit_test(top, point) == Some(TopBarHit::ActivateDocumentTab(id)) {
                self.document_tabs.interaction = bar
                    .begin_document_tab_drag(top, id, point.x)
                    .map(|layout| TabStripInteraction::new(layout, self.viewport_width));
            }
        }
    }

    pub(crate) fn drag_document_tab(&mut self, x: f32) -> Option<bool> {
        let gesture = self.document_tabs.interaction.as_ref()?;
        if gesture.accepted() {
            return None;
        }
        let Some(scroll) = self.current_drag_scroll(gesture) else {
            return Some(self.cancel_document_tab_drag());
        };
        let now = self.host.now_ms();
        let reduced = self.host.editor_state().editor_ui.reduced_motion;
        self.document_tabs
            .interaction
            .as_mut()?
            .track_pointer(x, scroll, now, reduced);
        Some(self.publish_document_tab_motion())
    }

    pub(crate) fn document_tab_drag_started(&self) -> bool {
        self.document_tabs
            .interaction
            .as_ref()
            .is_some_and(|gesture| !gesture.accepted() && gesture.preview.is_some())
    }

    pub(crate) fn document_tab_pointer_owned(&self) -> bool {
        self.document_tabs
            .interaction
            .as_ref()
            .is_some_and(|gesture| !gesture.accepted())
    }

    fn current_drag_scroll(&self, gesture: &TabStripInteraction) -> Option<f32> {
        // A cancelled switch or an unrelated activation must not reorder a
        // tab whose current pointer press did not activate it.
        if !self.document_strip_owns_pointer()
            || Some(gesture.layout.id()) != self.document_tabs.active
            || self.viewport_width != gesture.window_width
            || !gesture
                .layout
                .matches(self.document_tabs.slots.iter().map(|slot| slot.id))
            || (gesture.preview.is_some()
                && self
                    .host
                    .editor_state()
                    .editor_ui
                    .document_tab_presentation
                    .is_none())
        {
            return None;
        }
        TopBar::for_editor(self.host.editor_state())
            .document_tab_drag_scroll(top_bar_rect(self.viewport_width), &gesture.layout)
    }

    pub(crate) fn release_document_tab_drag(&mut self) -> bool {
        let Some(gesture) = self.document_tabs.interaction.as_ref() else {
            return false;
        };
        if gesture.accepted() {
            return false;
        }
        if gesture.preview.is_none() {
            self.document_tabs.interaction = None;
            return false;
        }
        if self.current_drag_scroll(gesture).is_none() {
            return self.cancel_document_tab_drag();
        }
        let now = self.host.now_ms();
        let reduced = self.host.editor_state().editor_ui.reduced_motion;
        if let Some(gesture) = self.document_tabs.interaction.as_mut() {
            gesture.accept(now, reduced);
        }
        self.advance_document_tab_motion();
        true
    }

    fn finish_document_tab_drop(&mut self) -> bool {
        if !self
            .document_tabs
            .interaction
            .as_ref()
            .is_some_and(TabStripInteraction::accepted)
        {
            return false;
        }
        let accepted = self
            .document_tabs
            .interaction
            .take()
            .expect("accepted drop");
        self.host
            .editor_state_mut()
            .editor_ui
            .document_tab_presentation = None;
        let slots = &mut self.document_tabs.slots;
        if let Some(preview) = accepted
            .preview
            .filter(|_| accepted.layout.matches(slots.iter().map(|slot| slot.id)))
        {
            if let Some(from) = slots.iter().position(|slot| slot.id == preview.id) {
                if from != preview.target_index {
                    let moved = slots.remove(from);
                    slots.insert(preview.target_index, moved);
                    // Keep the scroll offset fixed across the visual-to-ledger
                    // handoff. Selection did not change when the order changed.
                    self.sync_document_tab_view();
                }
            }
        }
        self.refresh_moving_document_tab_hover();
        true
    }

    pub(crate) fn advance_document_tab_motion(&mut self) -> bool {
        let Some(gesture) = self.document_tabs.interaction.as_ref() else {
            return false;
        };
        let ui = &self.host.editor_state().editor_ui;
        // An editor viewport change (e.g. a window partition) can reach the
        // clock without a physical Resized event first.
        let resized = self.viewport_width != gesture.window_width;
        if gesture.settle_due(self.host.now_ms(), ui.reduced_motion)
            || (gesture.accepted() && resized)
        {
            return self.finish_document_tab_drop();
        }
        if !gesture.accepted()
            && (resized
                || !self.document_strip_owns_pointer()
                || (gesture.preview.is_some() && ui.document_tab_presentation.is_none()))
        {
            return self.cancel_document_tab_drag();
        }
        let settling = gesture.accepted();
        let changed = self.publish_document_tab_motion();
        if settling && changed {
            self.refresh_moving_document_tab_hover();
        }
        changed
    }

    pub(crate) fn next_document_tab_deadline_ms(&self) -> Option<u64> {
        self.document_tabs
            .interaction
            .as_ref()?
            .next_deadline_ms(self.host.now_ms())
    }

    fn publish_document_tab_motion(&mut self) -> bool {
        let now = self.host.now_ms();
        let ui = &mut self.host.editor_state_mut().editor_ui;
        let next = self
            .document_tabs
            .interaction
            .as_mut()
            .and_then(|gesture| gesture.presentation(now, ui.reduced_motion));
        if ui.document_tab_presentation == next {
            return false;
        }
        ui.document_tab_presentation = next;
        true
    }

    pub(crate) fn cancel_document_tab_drag(&mut self) -> bool {
        let Some(gesture) = self.document_tabs.interaction.as_ref() else {
            return false;
        };
        if gesture.accepted() {
            return false;
        }
        if gesture.preview.is_some() {
            if let Some(window) = self.window.as_ref() {
                window.set_cursor(winit::window::CursorIcon::Default);
            }
        }
        self.document_tabs.interaction = None;
        self.host
            .editor_state_mut()
            .editor_ui
            .document_tab_presentation = None;
        true
    }

    pub(super) fn cancel_other_document_tab_drag(&mut self, id: DocumentTabId) {
        if self
            .document_tabs
            .interaction
            .as_ref()
            .is_some_and(|gesture| gesture.layout.id() != id)
            && self.cancel_document_tab_drag()
        {
            self.request_redraw(true);
        }
    }

    /// A layout or ledger mutation may retire the presentation, but a valid
    /// accepted release must be applied before new slots are installed.
    pub(crate) fn interrupt_document_tab_strip(&mut self) {
        if self.cancel_document_strip_pointer() | self.finish_document_tab_drop() {
            self.request_redraw(true);
        }
    }

    pub(super) fn reconcile_document_tab_motion(&mut self) {
        if let Some(gesture) = self.document_tabs.interaction.as_ref() {
            if gesture.accepted() {
                let bar = TopBar::for_editor(self.host.editor_state());
                if bar
                    .document_tab_drag_scroll(top_bar_rect(self.viewport_width), &gesture.layout)
                    .is_none()
                {
                    self.finish_document_tab_drop();
                }
            } else if self.current_drag_scroll(gesture).is_none() {
                self.cancel_document_tab_drag();
            }
        }
    }

    fn refresh_moving_document_tab_hover(&mut self) {
        use op_editor_core::TopBarButton as B;
        let pointer = self
            .tab_under_pointer()
            .map(|_| Point2D::new(self.cursor_x, self.cursor_y));
        let previous = self.host.editor_state().editor_ui.topbar_button_hover;
        if pointer.is_some()
            || matches!(
                previous,
                Some(B::ActivateDocumentTab(_) | B::CloseDocumentTab(_))
            )
        {
            self.host
                .refresh_top_bar_button_hover(top_bar_rect(self.viewport_width), pointer);
        }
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
