//! Profile-local text transcripts. Each conversation has its own private, atomically
//! replaced file so saving a document does not rewrite other documents' conversations.
use super::*;
use op_editor_core::chat::{ChatMessage, ChatRole, ChatState, ChatToolCall};
use op_editor_core::chat_activity::{ChatActivity, ChatCompletion};
use op_editor_core::editor_ui_state::onboarding::{HistoryEntry, HistoryTarget};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SavedMessage {
    role: ChatRole,
    content: String,
    agent: Option<String>,
    agent_color: Option<String>,
    activities: Vec<ChatActivity>,
    tools: Vec<ChatToolCall>,
    completion: Option<ChatCompletion>,
    worker_group: Option<u32>,
    worker_screen: Option<String>,
}

impl From<&ChatMessage> for SavedMessage {
    fn from(msg: &ChatMessage) -> Self {
        Self {
            role: msg.role,
            content: msg.content.clone(),
            agent: msg.agent_name.clone(),
            agent_color: msg.agent_color.clone(),
            activities: msg.activities.clone(),
            tools: msg.tool_calls.clone(),
            completion: msg.completion,
            worker_group: msg.design_worker_group,
            worker_screen: msg.design_worker_screen.clone(),
        }
    }
}

impl SavedMessage {
    fn restore(&self) -> ChatMessage {
        let mut msg = match self.role {
            ChatRole::User => ChatMessage::user(&self.content),
            ChatRole::Assistant => ChatMessage::assistant(&self.content),
        };
        msg.agent_name = self.agent.clone();
        msg.agent_color = self.agent_color.clone();
        msg.activities = self.activities.clone();
        msg.tool_calls = self.tools.clone();
        msg.completion = self.completion;
        msg.design_worker_group = self.worker_group;
        msg.design_worker_screen = self.worker_screen.clone();
        msg
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Model {
    provider: usize,
    value: String,
    builtin: Option<String>,
    hosted: Option<String>,
}
impl From<&op_editor_core::chat::ModelEntry> for Model {
    fn from(entry: &op_editor_core::chat::ModelEntry) -> Self {
        Self {
            provider: entry.provider.index(),
            value: entry.value.clone(),
            builtin: entry.builtin_provider_id.clone(),
            hosted: entry.hosted_route_id().map(str::to_owned),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SavedChat {
    path: PathBuf,
    file_identity: Option<(u64, u64)>,
    order: u64,
    title: String,
    draft: String,
    messages: Vec<SavedMessage>,
    model: Option<Model>,
}

#[cfg(unix)]
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = path.metadata().ok()?;
    Some((meta.dev(), meta.ino()))
}
#[cfg(not(unix))]
fn file_identity(_: &Path) -> Option<(u64, u64)> {
    None
}

fn source_path(path: &Path) -> PathBuf {
    path.canonicalize()
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_owned())
}

fn now_order() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
        .min(u64::MAX as u128) as u64
}

pub(super) fn has_history(chat: &ChatState) -> bool {
    !chat.messages.is_empty() || !chat.input.text().trim().is_empty()
}
pub(super) fn title(chat: &ChatState) -> String {
    if chat.messages.is_empty() && op_editor_core::is_default_chat_title(&chat.title) {
        op_editor_core::suggest_chat_title(chat.input.text()).unwrap_or_else(|| chat.title.clone())
    } else {
        chat.title.clone()
    }
}

#[derive(Default)]
pub(super) struct ChatArchive {
    directory: Option<PathBuf>,
    records: BTreeMap<u64, SavedChat>,
    /// Runtime IDs remain process-local; the stored ID identifies the same conversation after reopening.
    bindings: HashMap<u64, u64>,
}

impl ChatArchive {
    pub(super) fn user() -> Self {
        crate::test_config_root::guard_user_config();
        op_config_store::ConfigStore::user()
            .ok()
            .map_or_else(Self::default, |store| Self::load(store.root()))
    }

    pub(super) fn load(root: &Path) -> Self {
        let directory = root.join("chat-history");
        let mut records = BTreeMap::new();
        if let Ok(entries) = std::fs::read_dir(&directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let Some(id) = path
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .and_then(|n| u64::from_str_radix(n, 16).ok())
                else {
                    continue;
                };
                if let Ok(Some(row)) = op_config_store::read_json_path::<SavedChat>(&path) {
                    if row.path.is_absolute()
                        && op_host_services::doc_io::is_supported_document(&row.path)
                    {
                        records.insert(id, row);
                    }
                }
            }
        }
        Self {
            directory: Some(directory),
            records,
            bindings: HashMap::new(),
        }
    }

    fn bind(&mut self, runtime: u64, key: u64) {
        self.bindings.retain(|_, id| *id != key);
        self.bindings.insert(runtime, key);
    }

    pub(super) fn path(&self, key: u64) -> Option<&Path> {
        Some(&self.records.get(&key)?.path)
    }
    pub(super) fn key(&self, runtime: u64) -> Option<u64> {
        self.bindings.get(&runtime).copied()
    }

    pub(super) fn capture(&mut self, path: &Path, state: &EditorState) {
        if !op_host_services::doc_io::is_supported_document(path) || state.is_bundled_library() {
            return;
        }
        let normalized = source_path(path);
        let Some(dir) = self.directory.clone() else {
            return;
        };
        self.prune(&normalized, state);
        let identity = file_identity(&normalized);
        for chat in state.chat.tabs().iter().filter(|chat| has_history(chat)) {
            let runtime = chat.instance_id();
            let key = match self.bindings.get(&runtime).copied() {
                Some(key) => key,
                None => loop {
                    let mut key = [0; 8];
                    if getrandom::fill(&mut key).is_err() {
                        return;
                    }
                    let key = u64::from_le_bytes(key);
                    if !self.records.contains_key(&key) {
                        break key;
                    }
                },
            };
            let order = if chat.last_user_turn_order == 0 {
                self.records
                    .get(&key)
                    .map_or_else(now_order, |old| old.order)
            } else {
                chat.last_user_turn_order
            };
            let row = SavedChat {
                path: normalized.clone(),
                file_identity: identity,
                order,
                title: title(chat),
                draft: chat.input.text().to_owned(),
                messages: chat.messages.iter().map(SavedMessage::from).collect(),
                model: chat.selected_model_entry().map(Model::from),
            };
            if self.records.get(&key) != Some(&row) {
                if let Err(error) =
                    op_config_store::write_json_path(&dir.join(format!("{key:016x}.json")), &row)
                {
                    eprintln!("[chat history] {error}");
                    continue;
                }
                self.records.insert(key, row);
            }
            self.bind(runtime, key);
        }
    }

    pub(super) fn forget(&mut self, runtime: u64) {
        if let Some(key) = self.bindings.remove(&runtime) {
            if let Some(dir) = &self.directory {
                if let Err(error) = std::fs::remove_file(dir.join(format!("{key:016x}.json"))) {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        eprintln!("[chat history] {error}");
                    }
                }
            }
            self.records.remove(&key);
        }
    }

    pub(super) fn prune(&mut self, path: &Path, state: &EditorState) {
        let path = source_path(path);
        let live: HashSet<_> = state
            .chat
            .tabs()
            .iter()
            .filter(|c| has_history(c))
            .map(ChatState::instance_id)
            .collect();
        let removed: Vec<_> = self
            .bindings
            .iter()
            .filter_map(|(&runtime, &key)| {
                (!live.contains(&runtime) && self.path(key) == Some(path.as_path()))
                    .then_some(runtime)
            })
            .collect();
        for runtime in removed {
            self.forget(runtime);
        }
    }

    pub(super) fn restore_document(&mut self, path: &Path, state: &mut EditorState) {
        let path = source_path(path);
        let identity = file_identity(&path);
        let mut records: Vec<_> = self
            .records
            .iter()
            .filter_map(|(&key, row)| {
                (row.path == path
                    || (identity.is_some() && row.file_identity == identity && !row.path.exists()))
                .then_some((row.order, key))
            })
            .collect();
        records.sort_unstable();
        for (_, key) in records {
            let row = self.records.get_mut(&key).unwrap();
            if row.path != path {
                row.path.clone_from(&path);
                if let Some(dir) = &self.directory {
                    if let Err(error) =
                        op_config_store::write_json_path(&dir.join(format!("{key:016x}.json")), row)
                    {
                        eprintln!("[chat history] {error}");
                    }
                }
            }
            if has_history(&state.chat) {
                state.chat.new_tab();
            }
            let chat = state.chat.active_mut();
            chat.title.clone_from(&row.title);
            chat.last_user_turn_order = row.order;
            chat.set_input_text(&row.draft);
            chat.messages = row.messages.iter().map(SavedMessage::restore).collect();
            if let Some(index) = row.model.as_ref().and_then(|model| {
                chat.available_models
                    .iter()
                    .position(|m| Model::from(m) == *model)
            }) {
                chat.selected_model = index;
            }
            self.bind(chat.instance_id(), key);
        }
    }

    pub(super) fn append_closed_rows(&self, rows: &mut Vec<(u64, HistoryEntry)>) {
        let live: HashSet<_> = rows
            .iter()
            .filter_map(|(_, row)| self.key(row.target.conversation))
            .collect();
        for (&key, row) in &self.records {
            if live.contains(&key) {
                continue;
            }
            let filename = row.path.file_name().unwrap_or_default().to_string_lossy();
            let source = chat_history::workspace_name(Some(&row.path)).map_or_else(
                || filename.to_string(),
                |name| format!("{name} · {filename}"),
            );
            rows.push((
                row.order,
                HistoryEntry {
                    target: HistoryTarget {
                        document: None,
                        conversation: key,
                    },
                    title: row.title.clone(),
                    source,
                },
            ));
        }
    }
}
