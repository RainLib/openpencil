//! Session-local Run Settings for whole-design versions. Identities are
//! stable across catalog reorderings and never carry provider credentials.

use super::{AgentProvider, ChatState, ModelEntry};

const DAEMON_PREFIX: &str = "daemon-builtin:";

/// What to change when exploring from the last committed design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IterationMode {
    #[default]
    Layout,
    Style,
    Creative,
}

impl IterationMode {
    pub const ALL: [Self; 3] = [Self::Layout, Self::Style, Self::Creative];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Layout => "textLayout.title",
            Self::Style => "ai.team.exploreStyle",
            Self::Creative => "ai.team.exploreCreative",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Layout => 0,
            Self::Style => 1,
            Self::Creative => 2,
        }
    }

    pub const fn wire_id(self) -> &'static str {
        match self {
            Self::Layout => "layout",
            Self::Style => "style",
            Self::Creative => "creative",
        }
    }
}

/// Exact built-in identity on `/api/ai/standard`, composed from the
/// existing model catalog. Server code must still check its own catalog.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuiltinVariantModel {
    pub provider: String,
    pub builtin_provider_id: String,
    pub model: String,
}

impl BuiltinVariantModel {
    pub fn is_well_formed(&self) -> bool {
        AgentProvider::from_wire_id(&self.provider)
            .is_some_and(|provider| provider.wire_id() == self.provider)
            && valid_id(&self.builtin_provider_id)
            && valid_id(&self.model)
    }
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VariantModelChoice {
    Local(BuiltinVariantModel),
    Daemon(BuiltinVariantModel),
    Hosted(String),
}

#[derive(Clone, Debug, Default)]
pub struct VersionModelSettings([Option<VariantModelChoice>; crate::MAX_VARIANT_COUNT as usize]);

impl VariantModelChoice {
    pub fn for_entry(entry: &ModelEntry) -> Option<Self> {
        if let Some(route) = &entry.hosted {
            // This protocol is advertised but cannot yet be dispatched by
            // the hosted transport. Leave it out of the explicit picker.
            return (route.protocol()
                != crate::hosted_model_catalog::HostedProtocol::OpenAiResponses)
                .then(|| Self::Hosted(route.route_id().into()));
        }
        let id = entry.builtin_provider_id.as_deref()?;
        let make_target = |id: &str, model: &str| {
            let target = BuiltinVariantModel {
                provider: entry.provider.wire_id().into(),
                builtin_provider_id: id.into(),
                model: model.into(),
            };
            target.is_well_formed().then_some(target)
        };
        if let Some(model) = entry.builtin_model_id() {
            return make_target(id, model).map(Self::Local);
        }
        let id = id.strip_prefix(DAEMON_PREFIX)?;
        let model = entry.value.strip_prefix(&format!("builtin:{id}:"))?;
        make_target(id, model).map(Self::Daemon)
    }
}

impl ChatState {
    pub fn sequential_exploration_count(&self) -> u8 {
        self.sequential_exploration
    }

    pub fn clear_sequential_exploration(&mut self) {
        self.sequential_exploration = 0;
    }

    /// Whether a catalog row may replace the main model on this surface.
    /// Browser-local credentials and CLI/ACP are not explicit slot routes.
    pub fn version_model_allowed(&self, entry: &ModelEntry, daemon: bool) -> bool {
        let main = self.selected_model_entry();
        match VariantModelChoice::for_entry(entry) {
            Some(VariantModelChoice::Local(_)) => {
                !daemon && main.is_none_or(|entry| entry.hosted.is_none())
            }
            Some(VariantModelChoice::Hosted(_)) => {
                !daemon && main.is_some_and(|entry| entry.hosted.is_some())
            }
            Some(VariantModelChoice::Daemon(_)) => {
                daemon
                    && matches!(
                        main.and_then(VariantModelChoice::for_entry),
                        Some(VariantModelChoice::Daemon(_))
                    )
            }
            None => false,
        }
    }

    /// Store a choice from the current catalog. `None` means follow the
    /// main model, not a copy of whatever the main model happens to be.
    pub fn set_version_model(
        &mut self,
        slot: usize,
        model_index: Option<usize>,
        daemon: bool,
    ) -> bool {
        if slot >= self.variant_models.0.len() {
            return false;
        }
        let choice = match model_index {
            None => None,
            Some(index) => {
                let Some(entry) = self.available_models.get(index) else {
                    return false;
                };
                if !self.version_model_allowed(entry, daemon) {
                    return false;
                }
                VariantModelChoice::for_entry(entry)
            }
        };
        self.variant_models.0[slot] = choice;
        true
    }

    pub fn reset_version_models(&mut self) {
        self.variant_models = Default::default();
    }

    pub fn version_models(&self, count: u8) -> &[Option<VariantModelChoice>] {
        &self.variant_models.0[..usize::from(count).min(self.variant_models.0.len())]
    }

    /// Resolve the stable identity again on send. A vanished row cannot
    /// turn into the new row at the old index or silently use the default.
    pub fn version_model_entry(
        &self,
        choice: &VariantModelChoice,
        daemon: bool,
    ) -> Option<&ModelEntry> {
        self.available_models.iter().find(|entry| {
            VariantModelChoice::for_entry(entry).as_ref() == Some(choice)
                && self.version_model_allowed(entry, daemon)
        })
    }
}

impl crate::EditorState {
    pub fn sequential_model_allowed(&self, entry: &ModelEntry, daemon: bool) -> bool {
        match VariantModelChoice::for_entry(entry) {
            Some(VariantModelChoice::Daemon(_)) if daemon => entry.local_sequential,
            Some(VariantModelChoice::Local(model)) if !daemon => {
                let mut matches = self
                    .editor_ui
                    .agent_settings
                    .builtin_agents
                    .iter()
                    .filter(|agent| agent.id == model.builtin_provider_id);
                matches.next().is_some_and(|agent| {
                    agent.supports_sequential_exploration()
                        && agent.kind.model_provider() == entry.provider
                        && agent.has_model(&model.model)
                }) && matches.next().is_none()
            }
            _ => false,
        }
    }

    pub fn sequential_exploration_available(&self, count: u8, daemon: bool) -> bool {
        !self.editor_ui.home.variants_unavailable
            && (2..=crate::MAX_VARIANT_COUNT).contains(&count)
            && self
                .chat
                .selected_model_entry()
                .is_some_and(|entry| self.sequential_model_allowed(entry, daemon))
            && self
                .chat
                .version_models(count)
                .iter()
                .flatten()
                .all(|choice| {
                    self.chat
                        .version_model_entry(choice, daemon)
                        .is_some_and(|entry| self.sequential_model_allowed(entry, daemon))
                })
    }

    pub fn set_sequential_exploration(&mut self, count: u8, daemon: bool) -> bool {
        if count != 0 && !self.sequential_exploration_available(count, daemon) {
            return false;
        }
        self.chat.sequential_exploration = count;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EditorState, LaunchRoute, MAX_VARIANT_COUNT};

    #[test]
    fn choices_are_bounded_catalog_identities_and_reset_without_a_document_undo() {
        let mut state = EditorState::new();
        let a = ModelEntry::builtin(
            AgentProvider::CodexCli,
            "service:a",
            "builtin:service:a:test:v1",
            "A",
        );
        let b = ModelEntry::builtin(
            AgentProvider::CodexCli,
            "service:b",
            "builtin:service:b:test:v1",
            "B",
        );
        let chat = &mut state.chat;
        chat.available_models = vec![a, b.clone(), ModelEntry::acp("tool-agent", "Not a model")];
        assert!(!chat.set_version_model(MAX_VARIANT_COUNT.into(), Some(1), false));
        assert!(!chat.set_version_model(0, Some(3), false));
        assert!(!chat.set_version_model(0, Some(2), false));
        assert!(chat.set_version_model(1, Some(1), false));
        let choice = chat.version_models(2)[1].clone().unwrap();
        chat.available_models.swap(0, 1);
        assert_eq!(chat.version_model_entry(&choice, false), Some(&b));
        chat.available_models.remove(0);
        assert!(chat.version_model_entry(&choice, false).is_none());
        chat.reset_version_models();
        assert!(chat
            .version_models(MAX_VARIANT_COUNT)
            .iter()
            .all(Option::is_none));
        assert!(state.history.past.is_empty());
        assert!(!state.is_dirty());
        assert_eq!(state.doc, EditorState::new().doc);
    }

    #[test]
    fn explicit_choices_stay_in_the_owning_chat_tab_and_only_composer_versions_use_them() {
        let mut state = EditorState::new();
        state.chat.available_models = vec![ModelEntry::builtin(
            AgentProvider::CodexCli,
            "local",
            "builtin:local:model",
            "Local",
        )];
        state.chat.agent_team_size = 6;
        assert!(state.chat.set_version_model(3, Some(0), false));
        assert!(!crate::agent_team::pin_composer_team_route(&mut state));
        state.chat.team_build_separate = true;
        assert!(crate::agent_team::pin_composer_team_route(&mut state));
        assert_eq!(state.chat.launch_route, LaunchRoute::Variants(6));
        assert!(!crate::agent_team::pin_composer_team_route(&mut state));
        state.chat.new_tab();
        assert!(state.chat.version_models(4)[3].is_none());
        state.chat.switch_to(0);
        assert!(state.chat.version_models(4)[3].is_some());
        state.chat.launch_route = LaunchRoute::Auto;
        state.editor_ui.home.variants_unavailable = true;
        assert!(!crate::agent_team::pin_composer_team_route(&mut state));
    }
}
