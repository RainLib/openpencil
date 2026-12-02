//! Chat-panel click dispatch shared by the native and web widget
//! hosts. Both `widget_host/click.rs` twins used to carry this ~250
//! line `match` verbatim; they now map their hit-test result through
//! [`apply_chat_hit`] and only run the platform tail each step asks
//! for (`mark_dirty`, transcript-cache owner rotation, chat transport,
//! …).
//!
//! Everything here is pure `EditorState` mutation plus the widget-layer
//! [`AIChatHit`] type, so it lives in op-editor-ui (wasm32-clean) rather
//! than op-editor-core.

use op_editor_core::{ButtonPressTarget, ChatFooterButton, EditorState};

use crate::widgets::{editor_state_ext, AIChatHit};

/// Residual host work after [`apply_chat_hit`] applied the shared
/// editor-state transition for a chat hit.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatClickStep {
    /// Press-drag only hit (drag handle / resize edge) — the click
    /// path does not consume it; the caller returns `false`.
    Unhandled,
    /// Consumed; the caller returns `true` WITHOUT marking dirty.
    Clean,
    /// Consumed; the caller marks dirty and returns `true`.
    Dirty,
    /// Blank press inside the panel chrome: the caller blurs every
    /// text input, marks dirty and returns `true`.
    BlankPress,
    /// The active chat session changed (new tab / tab switch): the
    /// caller rotates the transcript-cache owner, marks dirty and
    /// returns `true`.
    RotateChatOwner,
    /// The model picker was toggled. When `opening`, the caller also
    /// clears the hover state covered by the popup. Marks dirty and
    /// returns `true`.
    ModelPickerToggled { opening: bool },
    /// Host-specific follow-up — see [`ChatHostAction`].
    Host(ChatHostAction),
}

/// Chat actions whose implementation is genuinely per-host: the send
/// transport, the design-block applier, and the failed-subtask retry
/// pipeline (desktop-only machinery).
#[derive(Debug, Clone, PartialEq)]
pub enum ChatHostAction {
    /// Send affordance pressed.
    Send,
    /// Apply a transcript design block onto the document.
    ApplyDesignBlock { message_index: usize, text: String },
    /// Select and reveal a layer from a committed Agent result.
    RevealTeamResult(op_editor_core::NodeId),
    /// Retry a failed subtask row.
    RetrySubtask {
        message_index: usize,
        source_index: usize,
    },
}

fn team_result_node(state: &EditorState, hit: &AIChatHit) -> Option<op_editor_core::NodeId> {
    let AIChatHit::RevealTeamResult(message, member, result) = hit else {
        return None;
    };
    let ids = state
        .chat
        .transcript_messages()
        .get(*message)?
        .team_members
        .iter()
        .find(|record| &record.id == member)?
        .results
        .get(*result)?
        .node_ids
        .as_ref()?;
    ids.iter()
        .filter_map(op_editor_core::NodeId::new_opt)
        .find(|id| op_editor_core::walkers::find_node(state.active_children(), id).is_some())
}

#[test]
fn team_receipt_targets_actual_canvas_layers_without_touching_the_draft_on_hover() {
    use op_editor_core::{agent_team::*, ChatMessage, NodeId};

    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.1","children":[{"type":"frame","id":"landed","width":160,"height":90}]}"#,
    )
    .unwrap()
    .value;
    let mut state = EditorState::from_document(doc);
    state.chat.set_input_text("Keep this draft");
    state.chat.messages.push(ChatMessage::assistant_streaming());
    let member = TeamMemberId {
        session_id: "scratch".into(),
        index: 0,
    };
    let event = |update| TeamEvent::new(member.clone(), TeamKind::ScreenSplit, update);
    state.chat.record_team_event(event(TeamUpdate::Queued {
        assignment: TeamAssignment {
            name: "Agent".into(),
            color: "#111111".into(),
            label: "Fixture".into(),
            tasks: Vec::new(),
            model: None,
        },
    }));
    state.chat.record_team_event(event(TeamUpdate::Committed {
        task: "Fixture".into(),
        node_ids: vec!["deleted".into(), "landed".into()],
        node_count: 2,
    }));
    let hit = AIChatHit::RevealTeamResult(0, member.clone(), 0);
    assert!(set_team_result_hover(&mut state, Some(&hit)));
    assert_eq!(
        state.editor_ui.chat_team_result_hover,
        Some(NodeId::new("landed"))
    );
    assert_eq!(state.selection_count(), 0);
    assert_eq!(state.chat.input.text(), "Keep this draft");
    assert_eq!(
        apply_chat_hit(&mut state, hit.clone(), 0),
        ChatClickStep::Host(ChatHostAction::RevealTeamResult(NodeId::new("landed")))
    );
    state.active_children_mut().clear();
    assert_eq!(
        apply_chat_hit(&mut state, hit.clone(), 0),
        ChatClickStep::Clean
    );
    assert!(set_team_result_hover(&mut state, Some(&hit)));
    assert_eq!(state.editor_ui.chat_team_result_hover, None);
}

/// Hovering a real result does not change the selection, camera or draft.
pub fn set_team_result_hover(state: &mut EditorState, hit: Option<&AIChatHit>) -> bool {
    let id = hit.and_then(|hit| team_result_node(state, hit));
    if state.editor_ui.chat_team_result_hover == id {
        return false;
    }
    state.editor_ui.chat_team_result_hover = id;
    true
}

pub fn reveal_team_result<H: super::editor_navigation_host::NavigationHost + ?Sized>(
    host: &mut H,
    id: op_editor_core::NodeId,
) -> bool {
    let (w, h, _) = host.navigation_metrics();
    let (state, scene) = host.navigation_scene();
    state.editor_ui.chat_team_result_hover = None;
    super::editor_navigation::select_result(state, scene, id, w, h);
    host.navigation_invalidate();
    true
}

/// Map a chat hit onto the pressed-button wash target (footer chips,
/// header buttons, example cards).
pub fn chat_button_press_target(hit: &AIChatHit) -> Option<ButtonPressTarget> {
    if let Some(header) = editor_state_ext::chat_header_hover(hit) {
        return Some(ButtonPressTarget::ChatHeader(header));
    }
    if let AIChatHit::Example { index, .. } = hit {
        return Some(ButtonPressTarget::ChatExample(*index));
    }
    let footer = match hit {
        AIChatHit::OpenPromptCenter => ChatFooterButton::PromptCenter,
        AIChatHit::ToggleModelPicker => ChatFooterButton::ModelPicker,
        // The ⚡ chip is now the Parallel Agents chip — pressed state uses SpeedChip.
        AIChatHit::ToggleParallelAgentsPicker => ChatFooterButton::SpeedChip,
        AIChatHit::CycleAgentTeam => ChatFooterButton::AgentTeam,
        AIChatHit::CycleThinking => ChatFooterButton::ThinkingMode,
        AIChatHit::ToggleImageGen => ChatFooterButton::ImageGen,
        AIChatHit::AddAttachment | AIChatHit::ToggleComposerContext => {
            ChatFooterButton::AddAttachment
        }
        AIChatHit::Send => ChatFooterButton::Send,
        AIChatHit::Stop => ChatFooterButton::Stop,
        _ => return None,
    };
    Some(ButtonPressTarget::ChatFooter(footer))
}

/// Apply the shared editor-state transition for a chat-panel click and
/// report what the host still has to do.
pub fn apply_chat_hit(state: &mut EditorState, hit: AIChatHit, now_ms: u64) -> ChatClickStep {
    if let Some(target) = chat_button_press_target(&hit) {
        state.editor_ui.pressed_button = Some(target);
    }
    match hit {
        // Panel chrome that hit no control — blank press: blur every
        // input (the chat's own textarea included, DOM parity).
        AIChatHit::Inside => ChatClickStep::BlankPress,
        AIChatHit::InactiveComposerControl => ChatClickStep::Clean,
        // Same shared entry point the Asset Center card uses.
        AIChatHit::ClearPinnedStyle => {
            if state.editor_ui.clear_pinned_style_guide() {
                ChatClickStep::Dirty
            } else {
                ChatClickStep::Clean
            }
        }
        AIChatHit::FocusInput => {
            state.chat.focus_input_at_end(now_ms);
            state.chat.transcript_selection = None;
            ChatClickStep::Dirty
        }
        AIChatHit::SelectInputText(offset) => {
            state.chat.focused = true;
            state.chat.set_draft_preedit("", 0, 0, now_ms);
            state.chat.move_draft_caret_to(offset, false, now_ms);
            state.chat.transcript_selection = None;
            ChatClickStep::Dirty
        }
        AIChatHit::SelectDraftLayer(offset, _) => {
            state.select_chat_draft_layer(offset, now_ms);
            ChatClickStep::Dirty
        }
        AIChatHit::Send => ChatClickStep::Host(ChatHostAction::Send),
        AIChatHit::Stop => {
            state.chat.stop_streaming();
            ChatClickStep::Dirty
        }
        AIChatHit::StopMember(id) => {
            if state.chat.request_member_stop(&id) {
                ChatClickStep::Dirty
            } else {
                ChatClickStep::Clean
            }
        }
        AIChatHit::ToggleMemberRecord(message, id) => {
            if state.chat.toggle_member_record(message, id) {
                ChatClickStep::Dirty
            } else {
                ChatClickStep::Clean
            }
        }
        hit @ AIChatHit::RevealTeamResult(..) => team_result_node(state, &hit)
            .map(|id| ChatClickStep::Host(ChatHostAction::RevealTeamResult(id)))
            .unwrap_or(ChatClickStep::Clean),
        AIChatHit::ToggleTeamConversationMenu => {
            state.chat.team_conversation_menu_open ^= true;
            state.chat.blur_input(now_ms);
            state.chat.team_keyboard_focus = Some(super::ai_chat_team_conversation::TRIGGER);
            ChatClickStep::Dirty
        }
        AIChatHit::ChooseTeamConversation(member) => {
            if state.chat.select_team_conversation(member) {
                state.chat.blur_input(now_ms);
                state.chat.team_keyboard_focus = Some(super::ai_chat_team_conversation::TRIGGER);
                ChatClickStep::Dirty
            } else {
                ChatClickStep::Clean
            }
        }
        AIChatHit::JumpToTeam(offset) => {
            state.chat.team_conversation_menu_open = false;
            state.chat.blur_input(now_ms);
            state.chat.transcript_pinned = false;
            state.chat.transcript_scroll.offset = offset as f32;
            ChatClickStep::Dirty
        }
        AIChatHit::Example { prompt, .. } => {
            state.chat.set_input_text(prompt);
            state.chat.focus_input_at_end(now_ms);
            state.chat.transcript_selection = None;
            ChatClickStep::Dirty
        }
        // Drag handle + resize edges are press-drag gestures handled in
        // `apply_press` ahead of the click path; reaching here is a
        // path bypass.
        AIChatHit::DragHandle | AIChatHit::Resize(_) => ChatClickStep::Unhandled,
        AIChatHit::ToggleCollapse => {
            // A pinned chat (workspace dock or the rail's Chat tab) has
            // no minimized bar to collapse into; while the workspace is
            // up its own toggle owns collapse, and in the professional
            // editor the tab row does.
            if state.editor_ui.chat_pinned() {
                return ChatClickStep::Dirty;
            }
            // Same for the composer card's minimize glyph.
            if state.editor_ui.chat_composer_only() {
                state.editor_ui.enter_chat_tab();
                state.editor_ui.close_chat_model_picker();
                return ChatClickStep::Dirty;
            }
            // Touch chrome hosts the chat as a modal bottom sheet — there
            // is no minimized desktop bar to collapse INTO, so the chevron
            // CLOSES the sheet instead. Blur the input too: `chat.focused`
            // is what keeps the sheet tracking the software keyboard, so a
            // stale focus would leave the shell's IME session (and the
            // keyboard) alive over a sheet that no longer exists.
            if state.editor_ui.touch_chrome()
                && state.editor_ui.mobile_sheet
                    == Some(op_editor_core::size_class::MobileSheetKind::Ai)
            {
                state.editor_ui.mobile_sheet = None;
                state.chat.blur_input(now_ms);
                state.chat.collapsed = true;
                state.editor_ui.close_chat_model_picker();
                return ChatClickStep::Dirty;
            }
            let expanding = state.chat.is_minimized();
            state.chat.toggle_minimized();
            // Expanding from the bar hands the user straight to the
            // textarea — the bar reads as an input, so a click on it is
            // an intent to type.
            if expanding {
                state.chat.focus_input_at_end(now_ms);
            }
            state.editor_ui.close_chat_model_picker();
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleCanvasChatActivity => {
            let header = &mut state.editor_ui.pinned_chat_header;
            header.canvas_activity_collapsed = !header.canvas_activity_collapsed;
            ChatClickStep::Dirty
        }
        AIChatHit::OpenCanvasChatHistory => {
            state.editor_ui.enter_chat_tab();
            state.editor_ui.pinned_chat_header.menu_open = true;
            state.editor_ui.pinned_chat_header.history_scroll = 0.0;
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleMaximize => {
            // Pinned chat (see ToggleCollapse) has no floating size of
            // its own — the column's width is the panel width.
            if state.editor_ui.chat_pinned() {
                return ChatClickStep::Dirty;
            }
            // Composer-only: both glyphs on the card's header mean "open
            // the conversation", and the conversation's one home is the
            // rail's Agent tab. There is no floating panel to maximize.
            if state.editor_ui.chat_composer_only() {
                state.editor_ui.enter_chat_tab();
                state.editor_ui.close_chat_model_picker();
                return ChatClickStep::Dirty;
            }
            state.chat.maximized = !state.chat.maximized;
            state.chat.expand();
            state.editor_ui.close_chat_model_picker();
            ChatClickStep::Dirty
        }
        AIChatHit::PinnedHeader(control) => {
            super::ai_chat_workspace_header::activate(state, control, now_ms)
        }
        AIChatHit::NewChat => {
            // "+" opens a fresh, PRESERVED tab — the old tab keeps its
            // transcript intact (MT.1-review regression fix: `new_chat()`
            // reset/wiped the active tab in place, and the host drain then
            // pushed a SECOND tab → one "+" click double-created + wiped
            // history). `new_tab()` pushes one blank tab and activates it;
            // `pending_new_chat` rides to the host drain so it aborts the
            // in-flight turn WITHOUT creating another tab.
            state.chat.new_tab();
            state.chat.pending_new_chat = true;
            state.editor_ui.close_chat_model_picker();
            // Session set mutated: the host rotates the transcript-cache
            // owner NOW so a pre-paint pointer move can't cross-pair the
            // old tab's geometry with the new tab's messages.
            ChatClickStep::RotateChatOwner
        }
        AIChatHit::ToggleModelPicker => {
            use super::ai_chat_model_picker::composer;
            let compact = super::AIChatPlaceholder::from_editor(state).uses_composer_picker();
            let opening = state.editor_ui.toggle_chat_model_picker();
            if opening {
                // The chat picker is a read-only view of models already saved
                // in provider settings. Rebuild locally when it opens; model
                // discovery belongs exclusively to the settings workflow.
                state.rebuild_chat_models();
                // Close the parallel-agents picker when model picker opens.
                state.editor_ui.close_parallel_agents_picker();
                state.editor_ui.chat_model_picker_input.touch(now_ms);
                if compact {
                    // The search now owns input, but the draft keeps its
                    // caret and selection for Escape or choosing a model.
                    state.chat.focused = true;
                    composer::focus_search(state, now_ms);
                }
            } else if compact {
                state.chat.input.touch(now_ms);
            }
            ChatClickStep::ModelPickerToggled { opening }
        }
        AIChatHit::FocusModelSearch => {
            use super::ai_chat_model_picker::composer;
            if composer::owns_keyboard(state) {
                composer::focus_search(state, now_ms);
            } else {
                state.editor_ui.chat_model_picker_input.touch(now_ms);
            }
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleImageModelMenu => {
            super::ai_chat_model_picker::composer::toggle_image_menu(state);
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleSvgModelMenu => {
            super::ai_chat_model_picker::composer::toggle_svg_menu(state);
            ChatClickStep::Dirty
        }
        AIChatHit::InactiveModelPickerRow => ChatClickStep::Clean,
        AIChatHit::ConnectMoreModels => {
            // Same destination Home's picker sends it to: the agent
            // settings, on the tab that lists agents.
            if super::ai_chat_model_picker::composer::owns_keyboard(state) {
                state.chat.focused = false;
            }
            state.editor_ui.close_chat_model_picker();
            state.editor_ui.agent_settings_open = true;
            state.editor_ui.agent_settings.tab = op_editor_core::AgentSettingsTab::Agents;
            ChatClickStep::Dirty
        }
        AIChatHit::ClearModelSearch => {
            state.editor_ui.chat_model_picker_input.set_text("");
            state.editor_ui.chat_model_picker.scroll.offset = 0.0;
            state.editor_ui.chat_model_picker.hover = None;
            state.editor_ui.chat_model_picker.pressed = None;
            state.editor_ui.chat_model_picker_input.touch(now_ms);
            if super::ai_chat_model_picker::composer::owns_keyboard(state) {
                super::ai_chat_model_picker::composer::focus_search(state, now_ms);
            }
            ChatClickStep::Dirty
        }
        AIChatHit::SelectModel(idx) => {
            // Commit on press so the selected model and closed picker
            // appear in the first repaint. A deferred bare index could
            // also target the wrong row if saved provider settings changed
            // before pointer release.
            if super::ai_chat_model_picker::composer::owns_keyboard(state) {
                state.chat.input.touch(now_ms);
            }
            state.select_chat_model(idx);
            // The consumed press schedules the repaint; the document
            // layout scene is NOT stale for this UI-only preference
            // change, so no `mark_dirty`.
            ChatClickStep::Clean
        }
        AIChatHit::ShowModelReasoning(idx) => {
            if super::ai_chat_model_picker::composer::toggle_reasoning(state, idx, now_ms) {
                ChatClickStep::Dirty
            } else {
                ChatClickStep::Clean
            }
        }
        AIChatHit::CycleThinking => {
            state.chat.cycle_thinking_mode();
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleImageGen => {
            // A configured toggle flips in place. An unconfigured one must
            // NOT flip (an on-switch with nothing behind it is a lie) — the
            // press jumps to the Images settings tab instead, the same
            // destination the model picker's "connect more models" action
            // uses.
            let settings = &mut state.editor_ui.agent_settings;
            if settings.image_gen_available() {
                settings.image_gen_enabled = !settings.image_gen_enabled;
            } else {
                state.editor_ui.agent_settings_open = true;
                settings.tab = op_editor_core::AgentSettingsTab::Images;
            }
            ChatClickStep::Dirty
        }
        AIChatHit::CycleEffort => {
            state.chat.cycle_effort_level();
            ChatClickStep::Dirty
        }
        AIChatHit::OpenPromptCenter => {
            state.editor_ui.open_prompt_center(now_ms);
            ChatClickStep::Dirty
        }
        AIChatHit::OpenMcpSettings => {
            // Land on the tab that carries the toggle the notice is about —
            // dropping the user on the Agents tab would make them hunt for it.
            state.editor_ui.agent_settings.tab =
                op_editor_core::agent_settings::AgentSettingsTab::Mcp;
            state.editor_ui.agent_settings_open = true;
            ChatClickStep::Dirty
        }
        AIChatHit::CycleAgentTeam => {
            state.cycle_agent_team_size();
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleParallelAgentsPicker => {
            super::ai_chat_run_settings::toggle(state, now_ms);
            ChatClickStep::Dirty
        }
        AIChatHit::SetParallelAgents(n) => {
            if (1..=u32::from(op_editor_core::MAX_VARIANT_COUNT)).contains(&n) {
                state.set_agent_team_size(n);
            }
            ChatClickStep::Dirty
        }
        AIChatHit::SetTeamMode { separate } => {
            if !separate || !state.editor_ui.home.variants_unavailable {
                state.chat.team_build_separate = separate;
                if separate {
                    state.set_agent_team_size(
                        state
                            .chat
                            .agent_team_size
                            .clamp(1, op_editor_core::MAX_VARIANT_COUNT.into()),
                    );
                }
            }
            ChatClickStep::Dirty
        }
        AIChatHit::ResetVersionModels => {
            if super::ai_chat_run_settings::can_reset_models(state) {
                state.chat.reset_version_models();
            }
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleComposerContext => {
            super::composer_context_menu::toggle(state, false, now_ms);
            ChatClickStep::Dirty
        }
        AIChatHit::AddAttachment => {
            // The host event loop drains this flag, opens its platform
            // file picker, and stages the chosen file via
            // `ChatState::add_attachment`.
            state.chat.pending_attachment_pick = true;
            ChatClickStep::Dirty
        }
        AIChatHit::RemoveAttachment(idx) => {
            state.chat.remove_attachment(idx);
            ChatClickStep::Dirty
        }
        AIChatHit::RemoveMentionSkill => {
            state.chat.draft_context.skill = None;
            ChatClickStep::Dirty
        }
        AIChatHit::RemoveMentionFont(index) => {
            if index < state.chat.draft_context.font_families.len() {
                state.chat.draft_context.font_families.remove(index);
            }
            ChatClickStep::Dirty
        }
        AIChatHit::RemoveBrowserElement(index) => {
            let references = &mut state.chat.draft_context.browser_elements;
            if index < references.len() {
                references.remove(index);
            }
            ChatClickStep::Dirty
        }
        AIChatHit::ClearSelection => {
            state.clear_selection();
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleThinking(idx) => {
            state.chat.toggle_message_thinking(idx);
            ChatClickStep::Dirty
        }
        AIChatHit::ToggleToolCalls(idx) => {
            state.chat.toggle_message_tool_calls(idx);
            ChatClickStep::Dirty
        }
        AIChatHit::SetToolCallCardExpanded(msg_idx, tool_idx, expanded) => {
            state
                .chat
                .set_message_tool_call_expanded(msg_idx, tool_idx, expanded);
            ChatClickStep::Dirty
        }
        AIChatHit::SetDesignBlockExpanded(msg_idx, block_idx, expanded) => {
            state
                .chat
                .set_message_design_block_expanded(msg_idx, block_idx, expanded);
            ChatClickStep::Dirty
        }
        AIChatHit::SetActionStepExpanded(msg_idx, step_idx, expanded) => {
            state
                .chat
                .set_message_action_step_expanded(msg_idx, step_idx, expanded);
            ChatClickStep::Dirty
        }
        AIChatHit::RetrySubtask(message_index, source_index) => {
            ChatClickStep::Host(ChatHostAction::RetrySubtask {
                message_index,
                source_index,
            })
        }
        AIChatHit::CopyDesignBlock(text) => {
            state.chat.queue_copy_text(text);
            ChatClickStep::Dirty
        }
        AIChatHit::ApplyDesignBlock(message_index, text) => {
            ChatClickStep::Host(ChatHostAction::ApplyDesignBlock {
                message_index,
                text,
            })
        }
        AIChatHit::SelectTranscriptText(message_index, offset) => {
            state.chat.transcript_selection = Some(op_editor_core::chat::ChatTranscriptSelection {
                message_index,
                anchor: offset,
                focus: offset,
            });
            state.codegen.code_selection = None;
            state.chat.focused = false;
            ChatClickStep::Dirty
        }
        AIChatHit::SwitchTab(idx) => {
            // Pure editor-state change — a switch does NOT touch the run
            // binding (a run keeps streaming into its own bound tab).
            state.chat.switch_to(idx);
            state.rebuild_chat_models();
            state.editor_ui.close_chat_model_picker();
            // Active session changed: the host rotates the transcript-cache
            // owner synchronously so a pointer move arriving before the next
            // paint reads None instead of pairing the previous tab's cached
            // geometry with this tab's messages.
            ChatClickStep::RotateChatOwner
        }
        AIChatHit::CloseTab(idx) => {
            // Closing a tab can need to abort an in-flight run bound to it
            // (a session the widget layer can't reach), so defer to the
            // host runner: raise the request and let it do the close +
            // run-binding fix-up.
            state.editor_ui.pending_close_chat_tab = Some(idx);
            ChatClickStep::Dirty
        }
    }
}

/// Start an input-text selection drag from a chat press (host stores
/// its own drag-state struct around this).
pub fn begin_chat_input_selection(state: &mut EditorState, anchor: usize, now_ms: u64) {
    state.chat.focused = true;
    state.chat.set_draft_preedit("", 0, 0, now_ms);
    state.chat.move_draft_caret_to(anchor, false, now_ms);
    state.chat.transcript_selection = None;
    state.codegen.code_selection = None;
}

pub use super::editor_canvas_conversation::blur_floating_draft_for_canvas;

/// Move one visual line in the focused draft. A platform preedit owns its
/// arrows, and the draft keeps the chord even when no line exists above it.
pub fn step_chat_input_vertically(
    host: &mut impl super::editor_navigation_host::NavigationHost,
    down: bool,
    extend: bool,
) -> bool {
    if !host.navigation_state().chat.focused {
        return false;
    }
    if host.navigation_state().chat.input.composition().is_some() {
        return true;
    }
    let (w, h, now) = host.navigation_metrics();
    if let Some(rect) = host.navigation_composer(w, h) {
        let state = host.navigation_state();
        if let Some(offset) = super::AIChatPlaceholder::from_editor_at(state, now)
            .input_vertical_caret_offset(rect, down)
        {
            state.chat.move_draft_caret_to(offset, extend, now);
            host.navigation_invalidate();
        }
    }
    true
}

/// Start a transcript-text selection drag from a chat press.
pub fn begin_chat_transcript_selection(
    state: &mut EditorState,
    message_index: usize,
    anchor: usize,
) {
    state.chat.transcript_selection = Some(op_editor_core::chat::ChatTranscriptSelection {
        message_index,
        anchor,
        focus: anchor,
    });
    state.codegen.code_selection = None;
    state.chat.focused = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_and_searching_model_picker_never_queue_builtin_discovery() {
        let mut state = EditorState::new();
        state.editor_ui.agent_settings.add_builtin_agent_config(
            "Provider",
            "sk-test",
            "fallback",
            op_editor_core::BuiltinAgentKind::OpenAiCompat,
            "https://example.test/v1",
        );

        assert_eq!(
            apply_chat_hit(&mut state, AIChatHit::ToggleModelPicker, 42),
            ChatClickStep::ModelPickerToggled { opening: true }
        );
        assert_eq!(
            state
                .editor_ui
                .agent_settings
                .pending_builtin_model_catalog_refreshes
                .len(),
            0
        );

        state.editor_ui.chat_model_picker_input.set_text("fall");
        assert_eq!(
            apply_chat_hit(&mut state, AIChatHit::FocusModelSearch, 43),
            ChatClickStep::Dirty
        );
        assert_eq!(
            apply_chat_hit(&mut state, AIChatHit::ClearModelSearch, 44),
            ChatClickStep::Dirty
        );
        apply_chat_hit(&mut state, AIChatHit::ToggleModelPicker, 43);
        apply_chat_hit(&mut state, AIChatHit::ToggleModelPicker, 44);
        assert_eq!(
            state
                .editor_ui
                .agent_settings
                .pending_builtin_model_catalog_refreshes
                .len(),
            0,
            "chat picker interactions must never enter the provider discovery queue"
        );
    }

    #[test]
    fn switching_tabs_uses_saved_models_and_ignores_runtime_catalogs() {
        let mut state = EditorState::new();
        let id = state.editor_ui.agent_settings.add_builtin_agent_config(
            "Provider",
            "sk-test",
            "fallback",
            op_editor_core::BuiltinAgentKind::OpenAiCompat,
            "https://example.test/v1",
        );
        state.chat.new_tab();
        state.chat.switch_to(0);
        let request = state
            .editor_ui
            .agent_settings
            .begin_builtin_model_catalog_refresh(
                op_editor_core::BuiltinModelCatalogTarget::Agent(id.clone()),
                1,
            )
            .expect("catalog request");
        state
            .editor_ui
            .agent_settings
            .take_pending_builtin_model_catalog_refresh();
        let expected = state
            .editor_ui
            .agent_settings
            .builtin_model_catalog_config_for_request(&request)
            .expect("provider snapshot");
        assert!(state
            .editor_ui
            .agent_settings
            .apply_builtin_model_catalog_refresh_outcome_if_current(
                &expected,
                &request,
                op_editor_core::BuiltinModelCatalogRefreshOutcome::Success {
                    models: vec![op_editor_core::BuiltinModelOption::new(
                        "dynamic", "Dynamic",
                    )],
                },
            ));
        state.rebuild_chat_models();
        assert!(state.chat.tabs()[0]
            .available_models
            .iter()
            .any(|entry| entry.builtin_model_id() == Some("fallback")));
        assert!(!state.chat.tabs()[1]
            .available_models
            .iter()
            .any(|entry| entry.builtin_model_id() == Some("dynamic")));

        assert_eq!(
            apply_chat_hit(&mut state, AIChatHit::SwitchTab(1), 2),
            ChatClickStep::RotateChatOwner
        );
        assert!(state
            .chat
            .available_models
            .iter()
            .any(|entry| entry.builtin_model_id() == Some("fallback")));
        assert!(!state
            .chat
            .available_models
            .iter()
            .any(|entry| entry.builtin_model_id() == Some("dynamic")));
        assert!(state
            .editor_ui
            .agent_settings
            .pending_builtin_model_catalog_refreshes
            .is_empty());
    }
}
