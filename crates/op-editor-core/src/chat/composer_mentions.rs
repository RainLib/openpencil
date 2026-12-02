//! Structured references in the chat draft. The trigger is ordinary UTF-8
//! while the user types. Only confirming a result turns it into context.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{draft_layers::DraftReference, ChatState};

pub const MAX_CHAT_FONT_REFERENCES: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatSkillRef {
    Bundled(String),
    Installed { id: String, name: String },
}

impl ChatSkillRef {
    pub fn name(&self) -> &str {
        match self {
            Self::Bundled(name) | Self::Installed { name, .. } => name,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatTurnContext {
    pub skill: Option<ChatSkillRef>,
    pub font_families: Vec<String>,
    pub browser_elements: Vec<super::BrowserElementReference>,
    /// ID of the canvas note that supplied the instruction, separate from editable targets.
    pub canvas_note_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundledChatSkill {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledChatSkill {
    pub reference: ChatSkillRef,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatDocumentFile {
    /// Opaque desktop tab binding. A widget or Web request never supplies a path.
    pub id: u32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatProjectFile {
    /// Identity assigned by the Desktop host, never resolved as a path by a widget.
    pub id: u32,
    pub name: String,
    /// Display and filter metadata only, relative to the granted project folder.
    pub relative_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatProjectFiles {
    NeedsSavedDesign,
    Loading,
    Unavailable,
    Ready {
        files: Arc<Vec<ChatProjectFile>>,
        limited: bool,
    },
}

/// Host-supplied metadata, shared across chat tabs without hoisting skill
/// text or absolute paths into the editor. `None` means unavailable.
#[derive(Clone, Debug, Default)]
pub struct ChatMentionSources {
    pub attach_file: bool,
    /// Names resolved from the active document, not a process font registry.
    pub document_fonts: Option<Arc<Vec<String>>>,
    pub documents: Option<Arc<Vec<ChatDocumentFile>>>,
    pub project_files: Option<ChatProjectFiles>,
    pub bundled_skills: Option<Arc<Vec<BundledChatSkill>>>,
    pub installed_skills: Option<Arc<Vec<InstalledChatSkill>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MentionKind {
    Skill,
    Context,
}

impl MentionKind {
    pub fn marker(self) -> char {
        match self {
            Self::Skill => '/',
            Self::Context => '@',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MentionMenu {
    pub kind: MentionKind,
    start: usize,
    pub active: usize,
    pub first_visible: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MentionChoice {
    Skill(ChatSkillRef),
    FileChooser,
    DocumentFile(u32),
    ProjectFile(u32),
    ProjectFolderChooser,
    Font(String),
}

impl ChatState {
    /// Called only after a text insertion/IME commit, never from paint or a
    /// keydown that will also deliver a platform text event.
    pub(super) fn update_mention_after_insert(&mut self, inserted: &str) {
        if !self.focused {
            return;
        }
        let text = self.input.text();
        let caret = self.input_caret();
        if let Some(kind) = match inserted {
            "/" => Some(MentionKind::Skill),
            "@" => Some(MentionKind::Context),
            _ => None,
        } {
            if let Some(start) = caret.checked_sub(1) {
                let left = text.get(..start).and_then(|s| s.chars().next_back());
                let adjacent_atom = self
                    .draft_layer_atoms()
                    .iter()
                    .any(|atom| atom.offset + 2 == self.draft_selection().focus);
                if adjacent_atom
                    || left.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{'))
                {
                    self.mention_menu = Some(MentionMenu {
                        kind,
                        start,
                        active: 0,
                        first_visible: 0,
                    });
                    return;
                }
            }
        }
        self.reset_mention_highlight();
    }

    pub(super) fn reset_mention_highlight(&mut self) {
        if self.mention_query().is_none() {
            self.mention_menu = None;
        } else if let Some(menu) = self.mention_menu.as_mut() {
            menu.active = 0;
            menu.first_visible = 0;
        }
    }

    /// The Plus menu is an explicit intent, even at an interior caret.
    pub fn open_skill_menu(&mut self, now: u64) {
        if self.input.composition().is_some() {
            return;
        }
        self.move_draft_caret_to(self.draft_selection().focus, false, now);
        if self.insert_input_text("/", now) {
            self.mention_menu = Some(MentionMenu {
                kind: MentionKind::Skill,
                start: self.input_caret() - 1,
                active: 0,
                first_visible: 0,
            });
        }
    }

    pub fn mention_query(&self) -> Option<(MentionMenu, &str)> {
        let menu = self.mention_menu?;
        if !self.focused
            || self.input.composition().is_some()
            || !self.draft_selection().is_collapsed()
        {
            return None;
        }
        let token = self.input.text().get(menu.start..self.input_caret())?;
        let q = token.strip_prefix(menu.kind.marker())?;
        if q.contains(['\n', '\r', '@'])
            || match menu.kind {
                MentionKind::Skill => q.contains('/') || q.len() > 120,
                MentionKind::Context => q.len() > 320,
            }
        {
            return None;
        }
        Some((menu, q))
    }

    pub fn close_mention_menu(&mut self) -> bool {
        self.mention_menu.take().is_some()
    }

    /// Native indexing can stay in flight while the suggestion popup is
    /// temporarily hidden by IME preedit.
    pub fn context_mention_open(&self) -> bool {
        self.focused
            && self
                .mention_menu
                .is_some_and(|menu| menu.kind == MentionKind::Context)
    }

    pub fn set_mention_highlight(&mut self, active: usize, first_visible: usize) {
        if let Some(menu) = self.mention_menu.as_mut() {
            menu.active = active;
            menu.first_visible = first_visible;
        }
    }

    pub fn accept_mention(&mut self, choice: MentionChoice, now: u64) -> bool {
        let Some((menu, _)) = self.mention_query() else {
            return false;
        };
        let mut reference = None;
        match choice {
            MentionChoice::Skill(skill) if menu.kind == MentionKind::Skill => {
                if self.has_inline_layer_context() {
                    reference = Some(DraftReference::Skill(skill));
                } else {
                    self.draft_context.skill = Some(skill);
                }
            }
            MentionChoice::FileChooser if menu.kind == MentionKind::Context => {
                self.pending_attachment_pick = true;
                self.pending_any_attachment_pick = true;
            }
            MentionChoice::DocumentFile(id) if menu.kind == MentionKind::Context => {
                self.pending_chat_document_file = Some(id);
            }
            MentionChoice::ProjectFile(id) if menu.kind == MentionKind::Context => {
                self.pending_chat_project_file = Some(id);
            }
            MentionChoice::ProjectFolderChooser if menu.kind == MentionKind::Context => {
                self.pending_chat_project_folder_pick = true;
                // A folder grant is not an attachment. Keep the query and caret
                // in place while the host refreshes the available results.
                return true;
            }
            MentionChoice::Font(family) if menu.kind == MentionKind::Context => {
                let present = self.draft_context.font_families.contains(&family);
                if !present && self.draft_context.font_families.len() >= MAX_CHAT_FONT_REFERENCES {
                    return false;
                }
                if self.has_inline_layer_context() {
                    reference = Some(DraftReference::Font(family));
                } else if !present {
                    self.draft_context.font_families.push(family);
                }
            }
            _ => return false,
        }
        self.close_mention_menu();
        self.replace_mention(menu.start, self.input_caret(), reference, now);
        true
    }
}

#[cfg(test)]
#[path = "composer_mentions_tests.rs"]
mod tests;
