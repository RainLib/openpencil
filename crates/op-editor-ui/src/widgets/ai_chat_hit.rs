/// What a click inside the AI chat panel resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AIChatHit {
    /// Click landed inside disabled/non-actionable chat chrome. Host
    /// should consume it so the canvas underneath is not affected.
    Inside,
    /// A visibly disabled pinned composer target consumes the press without blurring the draft.
    InactiveComposerControl,
    /// Click landed on the input area — host should focus chat.
    FocusInput,
    /// Unpin the style guide named by the receipt row above the input.
    ClearPinnedStyle,
    /// Press landed on selectable input text at a mixed draft position.
    SelectInputText(usize),
    /// Select the inline atom at the first position. A text drag instead
    /// uses the second position, the edge nearer the pointer.
    SelectDraftLayer(usize, usize),
    /// Remove one staged reference, leaving the actual canvas selection alone.
    /// Click landed on the send affordance.
    Send,
    /// Click landed on the stop affordance shown during a streaming
    /// turn.
    Stop,
    /// Click landed on an example card; `prompt` fills the input.
    Example {
        index: usize,
        prompt: String,
    },
    /// Click landed on the header / margin — host should start a
    /// drag so the user can move the panel between canvas corners.
    DragHandle,
    /// Press landed on one of the invisible TS-style resize handles.
    Resize(ChatResizeEdge),
    /// Click on the chevron at the top-left of the header, or anywhere
    /// on the minimized bar — host flips `ChatState::minimized`.
    ToggleCollapse,
    /// Click on the maximize / restore affordance in the header.
    ToggleMaximize,
    ToggleCanvasChatActivity,
    OpenCanvasChatHistory,
    /// The professional editor's pinned conversation header (not the floating window).
    PinnedHeader(op_editor_core::PinnedChatControl),
    /// Click on the plus affordance in the header.
    NewChat,
    /// Click on the model chip (bottom-left of the input toolbar) —
    /// host toggles `ui.chat_model_picker.open` to open / close the
    /// model dropdown.
    ToggleModelPicker,
    /// Click on a model row in the open picker dropdown — payload
    /// is the index into `chat.available_models`
    /// (`Document::select_chat_model`).
    SelectModel(usize),
    ShowModelReasoning(usize),
    /// Click landed inside the model-picker search/header area.
    /// The picker owns keyboard input while open, so this consumes
    /// the click without closing the dropdown.
    FocusModelSearch,
    /// Click on the clear affordance inside the model-picker search.
    ClearModelSearch,
    ToggleImageModelMenu,
    ToggleSvgModelMenu,
    InactiveModelPickerRow,
    /// The model picker's 接入更多模型 footer action. Chrome as far as
    /// the row hit-test is concerned, so it needs its own variant or it
    /// paints as a blue action and does nothing.
    ConnectMoreModels,
    /// Click on the thinking-mode chip — host cycles
    /// `ChatState::thinking_mode`.
    CycleThinking,
    /// Click on the footer image-generation toggle. With a configured
    /// profile the host flips `agent_settings.image_gen_enabled`;
    /// otherwise the press opens Settings on the Images tab instead of
    /// toggling (an on-switch with nothing behind it is a lie).
    ToggleImageGen,
    /// Click on the effort chip — host cycles
    /// `ChatState::effort_level`.
    CycleEffort,
    /// Click on the prompt-library button — opens the Prompt Center.
    OpenPromptCenter,
    /// The pre-flight MCP notice above the input — opens Settings on the MCP
    /// tab so the missing integration is one click from the warning.
    OpenMcpSettings,
    /// Click on the footer Agent Team chip — host cycles
    /// `ChatState::agent_team_size`.
    CycleAgentTeam,
    /// Click on the ⚡ speed chip in its new role as the Parallel Agents chip
    /// — host toggles `EditorUiState::parallel_agents_picker_open`.
    ToggleParallelAgentsPicker,
    /// Click on a row inside the open Parallel Agents picker.
    /// Payload is the selected multiplier (1–6).
    SetParallelAgents(u32),
    SetTeamMode {
        separate: bool,
    },
    ResetVersionModels,
    /// Click on the attach button — host opens a file picker and
    /// stages the chosen file via `ChatState::add_attachment`.
    AddAttachment,
    ToggleComposerContext,
    /// Click on a staged-attachment chip — payload is the index
    /// into `chat.pending_attachments` to drop.
    RemoveAttachment(usize),
    RemoveMentionSkill,
    RemoveMentionFont(usize),
    RemoveBrowserElement(usize),
    /// Click on the selected-count chip's clear target — host clears
    /// the current canvas selection.
    ClearSelection,
    /// Click on a message's thinking-block header — host toggles
    /// `ChatMessage::thinking_collapsed` for that message index.
    ToggleThinking(usize),
    /// Click on a message's tool-calls panel header — host toggles
    /// `ChatMessage::tools_collapsed` for that message index.
    ToggleToolCalls(usize),
    /// Click on a single tool-call card header — host sets only
    /// that card's expanded override.
    SetToolCallCardExpanded(usize, usize, bool),
    /// Click on a single design JSON card header — host sets only
    /// that card's expanded override.
    SetDesignBlockExpanded(usize, usize, bool),
    /// Click on a subtask step-card header — host sets only that
    /// step's expanded override.
    SetActionStepExpanded(usize, usize, bool),
    /// Click on a design JSON card's copy affordance.
    CopyDesignBlock(String),
    RevealTeamResult(usize, op_editor_core::agent_team::TeamMemberId, usize),
    /// Click on an expanded design JSON card's apply affordance.
    ApplyDesignBlock(usize, String),
    /// Press on selectable transcript text.
    SelectTranscriptText(usize, usize),
    /// Click on tab `i`'s body (but not its × close button) — host
    /// calls `state.chat.switch_to(i)`. Wired in MT.3.
    SwitchTab(usize),
    /// Click on tab `i`'s close × glyph — host calls
    /// `state.chat.close_tab(i)`. Wired in MT.3.
    CloseTab(usize),
    /// Click on a failed subtask row's "Retry" icon —
    /// `(message_index, activity/source_index)`. Host calls
    /// `state.chat.begin_subtask_retry(message_index, source_index)`.
    RetrySubtask(usize, usize),
    ToggleMemberRecord(usize, op_editor_core::agent_team::TeamMemberId),
    StopMember(op_editor_core::agent_team::TeamMemberId),
    ToggleTeamConversationMenu,
    ChooseTeamConversation(Option<op_editor_core::agent_team::TeamMemberId>),
    /// Return to the latest admitted team at this whole-CSS-pixel transcript offset.
    JumpToTeam(u32),
}

/// Everything a host needs from the chat panel for a single cursor event,
/// resolved from ONE canonical transcript build.
///
/// Hosts handling a cursor move used to call `hit_test` (header-hover) and
/// `design_block_hover_at` separately — and native additionally re-ran
/// `hit_test` from its cursor-hint pass — so a physical move over the
/// transcript fingerprinted the whole message list two or three times. A single
/// [`AIChatPlaceholder::cursor_probe`](super::AIChatPlaceholder::cursor_probe)
/// resolves the canonical layout once and returns both results, so the move
/// fingerprints the transcript at most once.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatCursorProbe {
    /// The hit under the cursor — identical to
    /// [`AIChatPlaceholder::hit_test`](super::AIChatPlaceholder::hit_test).
    pub hit: Option<AIChatHit>,
    /// The `(message_index, block_index)` design block under the cursor, if any
    /// — identical to [`AIChatPlaceholder::design_block_hover_at`](super::AIChatPlaceholder::design_block_hover_at).
    pub design_block_hover: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatResizeEdge {
    N,
    S,
    E,
    W,
    Ne,
    Nw,
    Se,
    Sw,
}

impl From<super::ai_chat_transcript::TranscriptHit> for AIChatHit {
    fn from(hit: super::ai_chat_transcript::TranscriptHit) -> Self {
        match hit {
            super::ai_chat_transcript::TranscriptHit::ToggleThinking(i) => Self::ToggleThinking(i),
            super::ai_chat_transcript::TranscriptHit::ToggleToolCalls(i) => {
                Self::ToggleToolCalls(i)
            }
            super::ai_chat_transcript::TranscriptHit::SetToolCallCardExpanded(
                message_index,
                tool_index,
                expanded,
            ) => Self::SetToolCallCardExpanded(message_index, tool_index, expanded),
            super::ai_chat_transcript::TranscriptHit::SetDesignBlockExpanded(
                message_index,
                block_index,
                expanded,
            ) => Self::SetDesignBlockExpanded(message_index, block_index, expanded),
            super::ai_chat_transcript::TranscriptHit::SetActionStepExpanded(
                message_index,
                step_index,
                expanded,
            ) => Self::SetActionStepExpanded(message_index, step_index, expanded),
            super::ai_chat_transcript::TranscriptHit::CopyDesignBlock(text) => {
                Self::CopyDesignBlock(text)
            }
            super::ai_chat_transcript::TranscriptHit::ApplyDesignBlock(message_index, text) => {
                Self::ApplyDesignBlock(message_index, text)
            }
            super::ai_chat_transcript::TranscriptHit::RetrySubtask(message_index, source_index) => {
                Self::RetrySubtask(message_index, source_index)
            }
            super::ai_chat_transcript::TranscriptHit::ToggleMemberRecord(index, id) => {
                Self::ToggleMemberRecord(index, id)
            }
            super::ai_chat_transcript::TranscriptHit::StopMember(id) => Self::StopMember(id),
            super::ai_chat_transcript::TranscriptHit::OpenTeamConversation(id) => {
                Self::ChooseTeamConversation(Some(id))
            }
            super::ai_chat_transcript::TranscriptHit::RevealTeamResult(message, member, result) => {
                Self::RevealTeamResult(message, member, result)
            }
        }
    }
}
