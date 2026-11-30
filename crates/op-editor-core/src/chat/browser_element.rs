//! A committed Browser pick attached to one draft, not an editable layer.

use serde::Serialize;

use super::{ChatRole, ChatState};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BrowserElementReference {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The outer document selector followed by selectors inside open shadow roots.
    pub selectors: Vec<String>,
    pub label: String,
}

impl ChatState {
    /// A stale native selection may have been staged by the input but not yet
    /// handed to the agent runtime. Do not remove it from already-sent turns.
    pub fn discard_browser_element(&mut self) -> bool {
        let changed = self.draft_context.browser_element.take().is_some();
        if self.pending_context.browser_element.take().is_none() {
            return changed;
        }
        if let Some(message) = self
            .messages
            .iter_mut()
            .rev()
            .find(|message| message.role == ChatRole::User)
        {
            message.context.browser_element = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference() -> BrowserElementReference {
        BrowserElementReference {
            page: None,
            selectors: vec!["#fixture".into()],
            label: "section".into(),
        }
    }

    #[test]
    fn browser_element_freezes_at_send_and_discard_only_revokes_unlaunched_turns() {
        let mut chat = ChatState::default();
        chat.set_input_text("First request");
        chat.draft_context.browser_element = Some(reference());
        assert!(chat.begin_send());
        let launched = chat.take_pending_turn().unwrap();
        assert_eq!(launched.context.browser_element, Some(reference()));
        assert_eq!(launched.prompt, "First request");
        assert!(!chat.discard_browser_element());
        assert_eq!(chat.messages[0].context.browser_element, Some(reference()));

        chat.set_input_text("Second request");
        chat.draft_context.browser_element = Some(reference());
        assert!(chat.begin_send());
        assert!(chat.discard_browser_element());
        let pending = chat.take_pending_turn().unwrap();
        assert_eq!(pending.prompt, "Second request");
        assert!(pending.context.browser_element.is_none());
        assert_eq!(chat.messages[0].context.browser_element, Some(reference()));
        assert!(chat.messages[2].context.browser_element.is_none());
    }
}
