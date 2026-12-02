//! Resolve explicit composer context at the host boundary, after routing has
//! read the author's original request. Labels are never substituted for skill
//! bodies, and a Web request can select only a built-in catalog name.

use std::sync::{atomic::AtomicBool, Arc, OnceLock};

use op_ai::chat_provider::{ChatAttachment, ChatDelta, ChatProvider, ChatRequest};
use op_editor_core::chat::composer_mentions::{BundledChatSkill, ChatSkillRef, ChatTurnContext};

pub fn bundled_catalog() -> &'static Arc<Vec<BundledChatSkill>> {
    static CATALOG: OnceLock<Arc<Vec<BundledChatSkill>>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut rows: Vec<_> = op_ai_skills::loader::get_skill_registry()
            .iter()
            .map(|entry| BundledChatSkill {
                name: entry.meta.name.clone(),
                description: entry.meta.description.clone(),
            })
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        Arc::new(rows)
    })
}

#[derive(Clone, Default)]
pub struct ResolvedChatContext {
    appendix: Arc<str>,
    browser_elements: Arc<[String]>,
    canvas_note_id: Option<Arc<str>>,
    files: Arc<[ChatAttachment]>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UnavailableSkill(String);

impl std::fmt::Display for UnavailableSkill {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "The selected skill {} is unavailable. Pick it again or remove it.",
            self.0
        )
    }
}

impl std::error::Error for UnavailableSkill {}

impl ResolvedChatContext {
    pub fn resolve(
        context: &ChatTurnContext,
        installed: impl FnOnce(&str, &str) -> Option<String>,
    ) -> Result<Self, UnavailableSkill> {
        let mut appendix = String::new();
        if let Some(skill) = &context.skill {
            let name = skill.name();
            let body = match skill {
                ChatSkillRef::Bundled(name) => {
                    op_ai_skills::loader::get_skill_by_name(name).map(|entry| entry.content.clone())
                }
                ChatSkillRef::Installed { id, name } => installed(id, name),
            }
            .filter(|body| !body.trim().is_empty())
            .ok_or_else(|| UnavailableSkill(name.to_owned()))?;
            appendix.push_str(&format!("\n\n## User-selected skill: {name}\nApply this skill where relevant to this turn. Keep the active tool and output protocol.\n\n{body}"));
        }
        if !context.font_families.is_empty() {
            let fonts = serde_json::to_string(&context.font_families).expect("strings serialize");
            appendix.push_str(&format!("\n\n## User-selected font family references\nThese are exact family names from the user's editor catalog. Use them where relevant to the request.\n{fonts}"));
        }
        Ok(Self {
            appendix: Arc::from(appendix),
            browser_elements: context
                .browser_elements
                .iter()
                .map(|element| {
                    serde_json::to_string(element).expect("Browser reference serializes")
                })
                .collect(),
            canvas_note_id: context.canvas_note_id.as_deref().map(Arc::from),
            files: Default::default(),
        })
    }

    /// Some routes create a fresh request (modify or orchestrator) instead
    /// of forwarding the composer's ChatRequest. Supply files on that path.
    pub fn with_files(mut self, files: Vec<ChatAttachment>) -> Self {
        self.files = files.into();
        self
    }

    pub fn apply(&self, request: &mut ChatRequest) {
        request.system_prompt.push_str(&self.appendix);
        for reference in self.browser_elements.iter() {
            // Page-controlled selector and label data stay out of the system
            // prompt. The author-facing draft and intent remain unchanged.
            request
                .user_message
                .push_str("\n\nSelected Browser element (reference data):\n");
            request.user_message.push_str(reference);
        }
        if let Some(id) = &self.canvas_note_id {
            request
                .user_message
                .push_str("\n\nSource canvas note ID (instruction reference): ");
            request
                .user_message
                .push_str(&serde_json::to_string(id.as_ref()).expect("ID serializes"));
        }
        if request.attachments.is_empty() && !self.files.is_empty() {
            request.attachments = self.files.to_vec();
        }
    }

    pub fn wrap(&self, provider: Box<dyn ChatProvider>) -> Box<dyn ChatProvider> {
        if self.is_empty() {
            provider
        } else {
            Box::new(ContextProvider {
                provider,
                context: self.clone(),
            })
        }
    }

    pub fn wrap_shared(&self, provider: Arc<dyn ChatProvider>) -> Arc<dyn ChatProvider> {
        if self.is_empty() {
            provider
        } else {
            Arc::new(ContextProvider {
                provider,
                context: self.clone(),
            })
        }
    }

    fn is_empty(&self) -> bool {
        self.appendix.is_empty()
            && self.browser_elements.is_empty()
            && self.canvas_note_id.is_none()
            && self.files.is_empty()
    }
}

struct ContextProvider<P> {
    provider: P,
    context: ResolvedChatContext,
}

type Deltas = Box<dyn Iterator<Item = ChatDelta> + Send>;

impl<P: AsRef<dyn ChatProvider> + Send + Sync> ChatProvider for ContextProvider<P> {
    fn provider_label(&self) -> &str {
        self.provider.as_ref().provider_label()
    }
    fn hosted_session_epoch(&self) -> Option<u64> {
        self.provider.as_ref().hosted_session_epoch()
    }
    fn supports_cancellable_send(&self) -> bool {
        self.provider.as_ref().supports_cancellable_send()
    }
    fn supports_joined_cancellable_send(&self) -> bool {
        self.provider.as_ref().supports_joined_cancellable_send()
    }
    fn supports_evidence_only_send(&self) -> bool {
        self.provider.as_ref().supports_evidence_only_send()
    }

    fn send(&self, mut request: ChatRequest) -> Deltas {
        self.context.apply(&mut request);
        self.provider.as_ref().send(request)
    }

    fn send_cancellable(&self, mut request: ChatRequest, cancel: Arc<AtomicBool>) -> Deltas {
        self.context.apply(&mut request);
        self.provider.as_ref().send_cancellable(request, cancel)
    }

    fn send_cancellable_joined(
        &self,
        mut request: ChatRequest,
        cancel: Arc<AtomicBool>,
    ) -> Option<Deltas> {
        self.context.apply(&mut request);
        self.provider
            .as_ref()
            .send_cancellable_joined(request, cancel)
    }
}

#[cfg(test)]
#[path = "chat_turn_context_tests.rs"]
mod tests;
