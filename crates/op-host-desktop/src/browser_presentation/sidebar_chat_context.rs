//! Bind one native picker generation to the document page and composer that
//! started it. The reference never enters editor history or Browser imports.

use crate::{DesktopApp, PaintedPageIdentity};

pub(super) struct PickerScope {
    browser_id: u64,
    token: u64,
    page: PaintedPageIdentity,
    chat: u64,
    shown_revision: Option<u64>,
}

impl PickerScope {
    fn belongs_to(
        &self,
        browser_id: u64,
        token: u64,
        page: &PaintedPageIdentity,
        chat: u64,
    ) -> bool {
        self.browser_id == browser_id
            && self.token == token
            && &self.page == page
            && self.chat == chat
    }

    fn show(&mut self, revision: u64) -> bool {
        if self.shown_revision.is_some_and(|seen| seen >= revision) {
            return false;
        }
        self.shown_revision = Some(revision);
        true
    }
}

impl DesktopApp {
    pub(super) fn begin_browser_chat_context(&mut self, browser_id: u64, token: u64) {
        if !self.current_browser_picker(browser_id, token) {
            return;
        }
        self.discard_browser_chat_context();
        self.browser_presentation.sidebar.picker_scope = Some(PickerScope {
            browser_id,
            token,
            page: self.active_page_paint_identity(),
            chat: self.host.editor_state().chat.instance_id(),
            shown_revision: None,
        });
        self.update_browser_chat_context(browser_id, token);
    }

    pub(super) fn update_browser_chat_context(&mut self, browser_id: u64, token: u64) {
        let page = self.active_page_paint_identity();
        let chat = self.host.editor_state().chat.instance_id();
        let sidebar = &mut self.browser_presentation.sidebar;
        let Some(scope) = sidebar.picker_scope.as_mut() else {
            return;
        };
        if !scope.belongs_to(browser_id, token, &page, chat) {
            return;
        }
        let snapshot = sidebar
            .session
            .as_ref()
            .filter(|(id, _)| *id == browser_id)
            .and_then(|(_, browser)| browser.native.picker_context(token));
        let Some((revision, element)) = snapshot else {
            // Start may arrive before the first click. A later empty/invalid
            // snapshot, including a navigation, clears any staged reference.
            if scope.shown_revision.is_some() {
                self.discard_browser_chat_context();
            }
            return;
        };
        if scope.show(revision) {
            self.discard_browser_chat_context();
            self.host
                .editor_state_mut()
                .chat
                .draft_context
                .browser_element = element;
            self.host.mark_editor_state_dirty();
            self.request_redraw(true);
        }
    }

    pub(crate) fn reconcile_browser_chat_context(&mut self) {
        let sidebar = &self.browser_presentation.sidebar;
        let Some(scope) = &sidebar.picker_scope else {
            // Reopening a parked document must not restore an old live pick.
            self.discard_browser_chat_context();
            return;
        };
        if !self.current_browser_picker(scope.browser_id, scope.token)
            || scope.page != self.active_page_paint_identity()
            || scope.chat != self.host.editor_state().chat.instance_id()
        {
            self.browser_presentation.sidebar.picker_scope = None;
            self.discard_browser_chat_context();
            return;
        }
        let current_revision = sidebar
            .session
            .as_ref()
            .and_then(|(_, browser)| browser.native.picker_context(scope.token))
            .map(|(revision, _)| revision);
        if scope.shown_revision != current_revision {
            // Updating the visible chip is done by the picker event. If a
            // queued Send wins that race, it must not use the older target.
            self.discard_browser_chat_context();
        }
    }

    fn current_browser_picker(&self, id: u64, token: u64) -> bool {
        let sidebar = &self.browser_presentation.sidebar;
        sidebar.open
            && sidebar.session.as_ref().is_some_and(|(current, browser)| {
                *current == id && browser.native.has_picker(token)
            })
    }

    fn discard_browser_chat_context(&mut self) {
        let mut changed = false;
        for chat in self.host.editor_state_mut().chat.tabs_mut() {
            changed |= chat.discard_browser_element();
        }
        if changed {
            self.host.mark_editor_state_dirty();
            self.request_redraw(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_chat_context_rejects_stale_dock_picker_page_and_chat() {
        let page = PaintedPageIdentity {
            document_epoch: 12,
            page_id: "fixture".into(),
            duplicate_index: None,
        };
        let mut binding = PickerScope {
            browser_id: 4,
            token: 6,
            page: page.clone(),
            chat: 13,
            shown_revision: None,
        };
        assert!(binding.belongs_to(4, 6, &page, 13));
        assert!(!binding.belongs_to(3, 6, &page, 13));
        assert!(!binding.belongs_to(4, 5, &page, 13));
        assert!(!binding.belongs_to(4, 6, &page, 14));
        assert!(!binding.belongs_to(
            4,
            6,
            &PaintedPageIdentity {
                document_epoch: 13,
                ..page
            },
            13
        ));
        assert!(binding.show(1));
        assert!(!binding.show(1));
        assert!(binding.show(4));
        assert!(!binding.show(2));
    }
}
