//! Real text chat shared by the ordinary fallback and the bundled viewer.
//! A bundled turn never enters the design writer or its tool loop.

use op_ai::chat_provider::{ChatHistoryRole, ChatProvider, ChatRequest};
use op_editor_core::EditorState;
use op_host_native::WidgetHostNative;
use op_host_services::chat_system_prompt::build_chat_system_prompt;
use op_host_services::chat_turn_context::ResolvedChatContext;

use super::super::{finalize_design_session_if_needed, ChatSession};
use super::providers::{chat_provider_for_selected_model, selected_provider_label};
use super::selected_cli_model_id;

pub(super) fn launch(
    host: &mut WidgetHostNative,
    current_chat: &mut Option<ChatSession>,
    effective_user_text: String,
    history: Vec<(ChatHistoryRole, String)>,
    context: &ResolvedChatContext,
) -> bool {
    launch_with_provider(
        host,
        current_chat,
        effective_user_text,
        history,
        context,
        chat_provider_for_selected_model,
    )
}

fn launch_with_provider(
    host: &mut WidgetHostNative,
    current_chat: &mut Option<ChatSession>,
    effective_user_text: String,
    history: Vec<(ChatHistoryRole, String)>,
    context: &ResolvedChatContext,
    provider_for_model: impl FnOnce(&WidgetHostNative) -> Option<Box<dyn ChatProvider>>,
) -> bool {
    let read_only = host.editor_state().is_bundled_library();
    let provider = (!read_only || host.editor_state().chat.selected_model_entry().is_some())
        .then(|| provider_for_model(host))
        .flatten();
    let Some(provider) = provider else {
        // Selected agent has no `ChatProvider` bridge (all fixed CLI
        // agents are wired today, so this is a stale-index / not-ready
        // builtin/ACP guard). Surface that honestly in the assistant
        // bubble instead of silently running a different agent (codex
        // stop-gate: silent reroute to Claude misled the user about
        // which CLI answered).
        //
        // Drop any in-flight session FIRST — otherwise the next
        // `pump` keeps streaming the previous agent's deltas into
        // this fresh error bubble (codex stop-gate: stale session
        // overwrote the unwired-agent error text).
        finalize_design_session_if_needed(host, current_chat, "teardown-backstop");
        *current_chat = None;
        let name = selected_provider_label(host);
        let chat = &mut host.editor_state_mut().chat;
        if let Some(msg) = chat.messages.last_mut() {
            msg.content = format!(
                "error: {name} chat is not available — no transport \
                 could be built for this selection. Pick another agent \
                 via the model chip."
            );
            // The turn is aborted — `begin_send` created this bubble
            // as `streaming`; clear it so the panel doesn't keep
            // animating a stream that will never arrive.
            msg.streaming = false;
        }
        // This turn consumed the staged attachments (they are already
        // copied into the user message); drop them so they don't leak
        // into the next send.
        chat.pending_attachments.clear();
        host.mark_editor_state_dirty();
        // No session started; report the transcript change so the
        // caller repaints the error.
        return true;
    };
    // Thread the per-turn knobs the chat panel carries into the
    // request, then clear the staged attachments — they belong to
    // this turn only. Every turn now carries the context-rich chat
    // system prompt (TS buildChatSystemPrompt port) — CLI transports
    // fold it (plus a history digest) into their prompt string.
    let system_prompt = if read_only {
        bundled_review_system_prompt(host.editor_state())
    } else {
        build_chat_system_prompt(host.editor_state(), &effective_user_text)
    };
    let model = selected_cli_model_id(host);
    let chat = &mut host.editor_state_mut().chat;
    let thinking = chat.thinking_mode;
    let effort = chat.effort_level;
    let attachments = std::mem::take(&mut chat.pending_attachments);
    let req = ChatRequest {
        system_prompt,
        user_message: effective_user_text,
        history,
        max_output_tokens: 4096,
        thinking,
        effort,
        attachments,
        model,
    };
    finalize_design_session_if_needed(host, current_chat, "teardown-backstop");
    *current_chat = Some(ChatSession::start(context.wrap(provider), req));
    true
}

fn bundled_review_system_prompt(state: &EditorState) -> String {
    let components = state.components.sorted_options();
    let names = components
        .iter()
        .map(|entry| entry.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "You are discussing a read-only, bundled OpenPencil pattern library. \
         Explain patterns and answer questions without altering the canvas, files, or settings. \
         To edit, direct the user to File > Save As to make a separate editable copy. \
         This library demonstrates a field log table, form, and confirmation dialog. \
         Reusable definitions: {names}."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_ai::chat_provider::ChatDelta;
    use op_editor_core::{AgentProvider, ModelEntry};
    use std::sync::mpsc::{self, SyncSender};
    use std::time::Duration;

    struct CapturingProvider(SyncSender<ChatRequest>);

    impl ChatProvider for CapturingProvider {
        fn provider_label(&self) -> &str {
            "In-memory test provider"
        }

        fn send(&self, request: ChatRequest) -> Box<dyn Iterator<Item = ChatDelta> + Send> {
            let _ = self.0.send(request);
            Box::new(std::iter::once(ChatDelta::TextDelta("A field log.".into())))
        }
    }

    #[test]
    fn bundled_plain_chat_checks_selected_model_then_uses_the_real_request_path() {
        let mut host = WidgetHostNative::new();
        let library = host.editor_state().clone().into_bundled_library();
        assert!(host.exchange_document_tab_state(Box::new(library)).is_ok());
        let before = host.editor_state().doc.clone();
        let mut current = None;
        assert!(launch_with_provider(
            &mut host,
            &mut current,
            "Question".into(),
            vec![],
            &Default::default(),
            |_| {
                panic!("a stale queued send must not resolve a fallback transport");
            }
        ));
        assert!(current.is_none());

        let entry = ModelEntry::new(AgentProvider::CodexCli, "fixture-model", "Fixture Model");
        let chat = &mut host.editor_state_mut().chat;
        chat.available_models = vec![entry];
        chat.selected_model = 0;
        let (tx, rx) = mpsc::sync_channel(1);
        assert!(launch_with_provider(
            &mut host,
            &mut current,
            "What is in the field log?".into(),
            vec![],
            &Default::default(),
            |_| Some(Box::new(CapturingProvider(tx))),
        ));
        let request = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("provider got the turn");
        assert!(request.system_prompt.contains("read-only"));
        assert!(request.system_prompt.contains("Save As"));
        assert_eq!(request.user_message, "What is in the field log?");
        assert_eq!(host.editor_state().doc, before);
    }
}
