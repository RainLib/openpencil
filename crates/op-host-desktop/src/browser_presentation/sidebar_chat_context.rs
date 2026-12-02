//! Bind one native picker generation to the document page and composer that
//! started it. The reference never enters editor history or Browser imports.

use op_editor_core::chat::{BrowserElementReference, ChatState};

use crate::{DesktopApp, PaintedPageIdentity};

pub(super) struct PickCommit {
    pub(super) element: Option<BrowserElementReference>,
    pub(super) append: bool,
}

fn same_element(a: &BrowserElementReference, b: &BrowserElementReference) -> bool {
    a.page == b.page && a.selectors == b.selectors
}

pub(super) struct PickerScope {
    browser_id: u64,
    token: u64,
    page: PaintedPageIdentity,
    chat: u64,
    shown_revision: Option<u64>,
    guest_page: u64,
    active: Option<BrowserElementReference>,
    draft_at_pick: String,
    caret_at_pick: usize,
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

    fn apply(&mut self, chat: &mut ChatState, commit: PickCommit) {
        let text = chat.input.text();
        let caret = chat.input_caret();
        let typed_separator = (text != self.draft_at_pick || caret != self.caret_at_pick)
            && text
                .get(..caret)
                .and_then(|prefix| prefix.chars().next_back())
                .is_some_and(char::is_whitespace);
        self.caret_at_pick = caret;
        if text != self.draft_at_pick {
            self.draft_at_pick.clear();
            self.draft_at_pick.push_str(text);
        }

        let previous = std::mem::replace(&mut self.active, commit.element.clone());
        chat.update_browser_references(|draft| {
            let previous =
                previous.and_then(|old| draft.iter().position(|item| same_element(item, &old)));
            let Some(element) = commit.element else {
                if let Some(index) = previous {
                    draft.remove(index);
                }
                return;
            };
            let duplicate = draft.iter().position(|item| same_element(item, &element));
            if let Some(index) = duplicate {
                draft[index] = element;
            } else if let Some(index) = previous.filter(|_| !commit.append && !typed_separator) {
                draft[index] = element;
            } else {
                draft.push(element);
            }
        });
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
        let Some((current, browser)) = self.browser_presentation.sidebar.session.as_ref() else {
            return;
        };
        if *current != browser_id
            || !self.browser_presentation.sidebar.open
            || !browser.native.has_picker(token)
        {
            return;
        }
        let page = self.active_page_paint_identity();
        let guest_page = browser.native.picker_page();
        let chat = &self.host.editor_state().chat;
        let chat_id = chat.instance_id();
        let draft_at_pick = chat.input.text().to_owned();
        let caret_at_pick = chat.input_caret();
        let same_draft = self
            .browser_presentation
            .sidebar
            .picker_scope
            .as_ref()
            .is_some_and(|scope| {
                scope.browser_id == browser_id
                    && scope.page == page
                    && scope.guest_page == guest_page
                    && scope.chat == chat_id
            });
        if !same_draft {
            self.discard_browser_chat_context();
        }
        self.browser_presentation.sidebar.picker_scope = Some(PickerScope {
            browser_id,
            token,
            page,
            chat: chat_id,
            shown_revision: None,
            guest_page,
            active: None,
            draft_at_pick,
            caret_at_pick,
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
        let Some((current, browser)) = sidebar.session.as_ref() else {
            return;
        };
        if *current != browser_id || scope.guest_page != browser.native.picker_page() {
            self.discard_browser_chat_context();
            return;
        }
        let Some((revision, commits)) = browser.native.take_picker_context(token) else {
            // Exiting inspect mode releases the page. Already attached chips
            // still belong to this composer and can be sent after disarming.
            return;
        };
        if scope.show(revision) && !commits.is_empty() {
            let chat = &mut self.host.editor_state_mut().chat;
            for commit in commits {
                scope.apply(chat, commit);
            }
            self.host.mark_editor_state_dirty();
            self.request_redraw(true);
        }
    }

    pub(crate) fn reconcile_browser_chat_context(&mut self) {
        let sidebar = &self.browser_presentation.sidebar;
        let Some(scope) = &sidebar.picker_scope else {
            self.discard_browser_chat_context();
            return;
        };
        let guest = sidebar.session.as_ref().filter(|(id, browser)| {
            *id == scope.browser_id && browser.native.picker_page() == scope.guest_page
        });
        if guest.is_none()
            || scope.page != self.active_page_paint_identity()
            || scope.chat != self.host.editor_state().chat.instance_id()
        {
            if let Some((_, browser)) = sidebar
                .session
                .as_ref()
                .filter(|(id, _)| *id == scope.browser_id)
            {
                browser.native.disarm_picker(scope.token);
            }
            self.browser_presentation.sidebar.picker_scope = None;
            self.discard_browser_chat_context();
            return;
        }
        let (id, token) = (scope.browser_id, scope.token);
        if let Some(revision) = guest.and_then(|(_, browser)| browser.native.picker_revision(token))
        {
            if scope.shown_revision != Some(revision) {
                // A new receipt can precede the queued UI event. Consume the
                // same receipt once before the host hands a pending turn off.
                self.update_browser_chat_context(id, token);
            }
        }
    }

    fn discard_browser_chat_context(&mut self) {
        let mut changed = false;
        for chat in self.host.editor_state_mut().chat.tabs_mut() {
            changed |= chat.discard_browser_elements();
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

    fn scope() -> PickerScope {
        PickerScope {
            browser_id: 4,
            token: 6,
            chat: 13,
            guest_page: 3,
            page: PaintedPageIdentity {
                document_epoch: 12,
                page_id: "fixture".into(),
                duplicate_index: None,
            },
            shown_revision: None,
            active: None,
            draft_at_pick: String::new(),
            caret_at_pick: 0,
        }
    }

    fn pick(id: &str, append: bool) -> PickCommit {
        PickCommit {
            append,
            element: Some(BrowserElementReference {
                page: Some("https://example.test/".into()),
                selectors: vec![id.into()],
                label: "div".into(),
            }),
        }
    }

    #[test]
    fn browser_chat_context_space_commits_another_element_without_leaving_the_composer() {
        let mut scope = scope();
        let mut chat = ChatState::default();
        chat.set_input_text("Compare");
        let panel = (chat.focused, chat.maximized);
        scope.apply(&mut chat, pick("#old", false));
        scope.apply(&mut chat, pick("#one", false));
        assert_eq!(chat.draft_context.browser_elements.len(), 1);
        chat.focus_input_at_end(8);
        chat.insert_input_text(" ", 9);
        chat.blur_input(10);
        scope.apply(&mut chat, pick("#two", false));
        scope.apply(&mut chat, pick("#three", true));
        scope.apply(&mut chat, pick("#two", true));
        let selectors = |context: &op_editor_core::chat::composer_mentions::ChatTurnContext| {
            context
                .browser_elements
                .iter()
                .map(|r| r.selectors[0].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(selectors(&chat.draft_context), ["#one", "#two", "#three"]);
        assert_eq!(chat.input.text(), "Compare ");
        assert_eq!((chat.focused, chat.maximized), panel);
        chat.draft_context.browser_elements.remove(0);
        scope.apply(&mut chat, pick("#four", true));
        assert_eq!(selectors(&chat.draft_context), ["#two", "#three", "#four"]);
        assert!(chat.begin_send());
        assert_eq!(
            selectors(&chat.take_pending_turn().unwrap().context),
            ["#two", "#three", "#four"]
        );
        assert!(chat.draft_context.browser_elements.is_empty());
    }

    #[test]
    fn browser_chat_context_chips_remove_one_same_tag_and_send_the_others() {
        let mut host = op_host_native::WidgetHostNative::new();
        let state = host.editor_state_mut();
        state.editor_ui.enter_chat_tab();
        state.chat.expand();
        state.chat.set_input_text("Compare the two cards");
        let mut scope = scope();
        for id in ["#one", "#two", "#three"] {
            scope.apply(&mut state.chat, pick(id, true));
        }
        if let Some(file) = std::env::var_os("OPENPENCIL_BROWSER_MULTI_CHIPS_PNG") {
            let mut surface = skia_safe::surfaces::raster_n32_premul((1200, 800)).unwrap();
            let mut backend = op_host_native::NativeBackend::with_dpi(1.0);
            let mut frame = op_host_native::NativeFrameBackend::new(&mut backend, surface.canvas());
            host.paint(&mut frame, 1200.0, 800.0);
            let png = surface
                .image_snapshot()
                .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
                .unwrap();
            std::fs::write(file, png.as_bytes()).unwrap();
        }
        let tree = host.accessibility_tree_update(1_200.0, 800.0);
        let remove = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Remove div · #two"))
            .unwrap()
            .0;
        assert!(host.apply_a11y_action(remove.0, false));
        let state = host.editor_state_mut();
        assert!(state.chat.begin_send());
        let turn = state.chat.take_pending_turn().unwrap();
        let context = op_host_services::chat_turn_context::ResolvedChatContext::resolve(
            &turn.context,
            |_, _| None,
        )
        .unwrap();
        let mut request = op_ai::chat_provider::ChatRequest {
            user_message: turn.prompt,
            ..Default::default()
        };
        context.apply(&mut request);
        assert!(request.user_message.contains("#one") && request.user_message.contains("#three"));
        assert!(!request.user_message.contains("#two"));
        assert!(request.system_prompt.is_empty());
    }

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
            guest_page: 3,
            active: None,
            draft_at_pick: String::new(),
            caret_at_pick: 0,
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
