//! A committed Browser pick attached to one draft, not an editable layer.

use serde::Serialize;

use super::{composer_mentions::ChatTurnContext, ChatRole, ChatState};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BrowserElementReference {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The outer document selector followed by selectors inside open shadow roots.
    pub selectors: Vec<String>,
    pub label: String,
}

impl ChatTurnContext {
    /// Two buttons or divs can have identical tag names. Prefer their IDs;
    /// structural selectors with no short ID get a visible ordinal.
    pub fn browser_chip_label(&self, index: usize) -> std::borrow::Cow<'_, str> {
        let element = &self.browser_elements[index];
        if self
            .browser_elements
            .iter()
            .filter(|e| e.label == element.label)
            .nth(1)
            .is_none()
        {
            return element.label.as_str().into();
        }
        let id = element.selectors.last().filter(|s| {
            s.starts_with('#')
                && !s.contains(" > ")
                && self
                    .browser_elements
                    .iter()
                    .filter(|e| e.selectors.last() == Some(*s))
                    .nth(1)
                    .is_none()
        });
        match id {
            Some(id) => format!("{} · {id}", element.label).into(),
            None => format!("{} · {}", element.label, index + 1).into(),
        }
    }
}

impl ChatState {
    /// A private-world click can reach the host between pressing Send and
    /// launching its request. Update the transcript and that same pending
    /// turn together. After launch, all new picks belong to the next draft.
    pub fn update_browser_references(
        &mut self,
        update: impl FnOnce(&mut Vec<BrowserElementReference>),
    ) {
        if self.pending_send.is_none() {
            update(&mut self.draft_context.browser_elements);
            return;
        }
        update(&mut self.pending_context.browser_elements);
        if let Some(message) = self
            .messages
            .iter_mut()
            .rev()
            .find(|m| m.role == ChatRole::User)
        {
            message
                .context
                .browser_elements
                .clone_from(&self.pending_context.browser_elements);
        }
    }

    /// A stale native selection may have been staged by the input but not yet
    /// handed to the agent runtime. Do not remove it from already-sent turns.
    pub fn discard_browser_elements(&mut self) -> bool {
        let changed = !self.draft_context.browser_elements.is_empty();
        self.draft_context.browser_elements.clear();
        if self.pending_context.browser_elements.is_empty() {
            return changed;
        }
        self.pending_context.browser_elements.clear();
        if let Some(message) = self
            .messages
            .iter_mut()
            .rev()
            .find(|message| message.role == ChatRole::User)
        {
            message.context.browser_elements.clear();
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
        chat.draft_context.browser_elements = vec![reference()];
        assert!(chat.begin_send());
        let launched = chat.take_pending_turn().unwrap();
        assert_eq!(launched.context.browser_elements, [reference()]);
        assert_eq!(launched.prompt, "First request");
        assert!(!chat.discard_browser_elements());
        assert_eq!(chat.messages[0].context.browser_elements, [reference()]);

        chat.set_input_text("Second request");
        chat.draft_context.browser_elements = vec![reference()];
        assert!(chat.begin_send());
        assert!(chat.discard_browser_elements());
        let pending = chat.take_pending_turn().unwrap();
        assert_eq!(pending.prompt, "Second request");
        assert!(pending.context.browser_elements.is_empty());
        assert_eq!(chat.messages[0].context.browser_elements, [reference()]);
        assert!(chat.messages[2].context.browser_elements.is_empty());
    }

    #[test]
    fn browser_elements_arriving_before_launch_stay_in_the_intended_turn() {
        let mut chat = ChatState::default();
        chat.set_input_text("Use both");
        let first = reference();
        let second = BrowserElementReference {
            selectors: vec!["#other".into()],
            ..first.clone()
        };
        chat.draft_context.browser_elements.push(first.clone());
        assert!(chat.begin_send());
        chat.update_browser_references(|elements| elements.push(second.clone()));
        assert_eq!(
            chat.messages[0].context.browser_chip_label(0),
            "section · #fixture"
        );
        assert_eq!(
            chat.messages[0].context.browser_chip_label(1),
            "section · #other"
        );
        assert_eq!(
            chat.take_pending_turn().unwrap().context.browser_elements,
            [first.clone(), second.clone()]
        );
        chat.update_browser_references(|elements| elements.push(second.clone()));
        assert_eq!(chat.draft_context.browser_elements, [second.clone()]);
        assert_eq!(chat.messages[0].context.browser_elements, [first, second]);
    }
}
