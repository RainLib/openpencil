//! Standard CLI classification and worker wiring.

use super::*;

pub(super) fn launch_cli_standard_turn(
    host: &mut WidgetHostNative,
    user_text: &str,
    layer_targets: Option<&[op_editor_core::NodeId]>,
    context: &ResolvedChatContext,
    current_chat: &mut Option<ChatSession>,
    current_design: &mut Option<DesignSession>,
) -> bool {
    // All three transports up front: classification + design run without
    // transcript history (TS classify/generate calls never join the chat
    // conversation); the chat route receives only its owning tab's history.
    let (Some(classify_provider), Some(chat_provider), Some(design_provider)) = (
        provider_for_selected_model(host),
        chat_provider_for_selected_model(host),
        provider_for_selected_model(host),
    ) else {
        return false;
    };
    let model = selected_cli_model_id(host);

    // Rust-only starter handling: classification resolves async on
    // the worker, which cannot mutate the doc — so the pristine
    // starter sample clears eagerly when the keyword pre-gate already
    // reads design intent. A keyword-design turn the LLM later
    // classifies as chat loses only the untouched starter sample.
    if matches!(classify_intent(user_text), Intent::Design) {
        // Same ordering rule as the builtin route: the scenario fact is read
        // while the page still shows what the user had.
        stamp_design_turn_scenario(host.editor_state_mut(), user_text);
        if crate::chat_session::allow_ai_bulk_write(host)
            && clear_fresh_starter_frame_for_design(host.editor_state_mut())
        {
            host.mark_editor_state_dirty();
        }
    }

    // Route inputs, post-clear (TS reads the live doc at this point).
    let state = host.editor_state();
    let page_children_empty = state.active_children().is_empty();
    // TS `hasSelection` folds into build_modify_plan's target pick.
    let history = trim_chat_history(
        &chat_history_from_transcript(&state.chat.messages),
        DEFAULT_MAX_MESSAGES,
        DEFAULT_MAX_CHARS,
    );
    let system_prompt = build_chat_system_prompt(state, user_text);
    let initial_state = op_editor_core::request_snapshot::chat_turn_snapshot(
        host.editor_state_mut(),
        layer_targets,
    );
    let modify_plan = op_host_services::chat_intent::build_modify_plan(&initial_state, user_text);
    let append_context =
        op_host_services::chat_intent::detect_append_intent(&initial_state, user_text);
    // Model identity is on the live chat tab, which the planning snapshot omits.
    let design_request =
        build_design_request(user_text.to_string(), host.editor_state(), append_context);
    // Same stash as the builtin/design-intent path above — this turn may or
    // may not actually classify as `DesignIntent::New` on the worker (the
    // classifier runs async), but setting it unconditionally is harmless:
    // the manual "Retry" button only ever reads it back alongside a
    // `failed_subtasks` entry, which nothing populates on a Chat/Modify
    // turn. `design_request` is moved into `CliTurnPlan` below (which itself
    // moves into the worker thread), so this must run BEFORE that move.
    stash_design_request_for_retry(host, &design_request);

    let chat = &mut host.editor_state_mut().chat;
    let thinking = chat.thinking_mode;
    let effort = chat.effort_level;
    let attachments = std::mem::take(&mut chat.pending_attachments);
    let chat_request = ChatRequest {
        system_prompt,
        user_message: user_text.to_string(),
        history,
        max_output_tokens: 4096,
        thinking,
        effort,
        attachments,
        model: model.clone(),
    };
    // TS generateDesignModification: fresh single-shot request — no
    // history, no attachments, provider-default thinking.
    let modify_request = modify_plan.map(|plan| ChatRequest {
        system_prompt: plan.system_prompt,
        user_message: plan.user_message,
        max_output_tokens: 8192,
        model: model.clone(),
        ..Default::default()
    });

    // Channels for all three routes; the worker drops the unused
    // ones, whose pumps then retire their sessions.
    let (chat_tx, chat_rx) = mpsc::channel::<ChatDelta>();
    let (executor, tool_rx) = chat_tool_channel();
    let (delta_tx, delta_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let indicator_epoch = op_editor_core::agent_indicators::begin();
    let design_abort = AbortFlag::new();
    crate::chat_session::finalize_design_session_if_needed(host, current_chat, "teardown-backstop");
    *current_chat = Some(
        ChatSession::from_channels_with_cancel(
            chat_rx,
            Some(tool_rx),
            design_abort.shared_atomic(),
        )
        .with_modify_document(host.document_epoch()),
    );
    *current_design = Some(DesignSession::from_channels_with_epoch_and_abort(
        delta_rx,
        cmd_rx,
        indicator_epoch,
        design_abort.clone(),
    ));

    let plan = op_host_services::chat_intent::CliTurnPlan {
        user_text: user_text.to_string(),
        page_children_empty,
        classify_provider,
        chat_provider: context.wrap(chat_provider),
        design_provider: context
            .clone()
            .with_files(chat_request.attachments.clone())
            .wrap(design_provider),
        chat_request,
        modify_request,
        design_request,
        initial_state,
        indicator_epoch,
        abort: design_abort,
        model,
    };
    let spawned = thread::Builder::new()
        .name("op-chat-intent".into())
        .spawn(move || {
            op_host_services::chat_intent::run_cli_turn(
                plan,
                chat_tx,
                executor.with_canvas_inspection(),
                delta_tx,
                cmd_tx,
            );
        });
    if let Err(err) = spawned {
        // Worker never started — un-park both sessions, end the epoch
        // begun above, and fall to the honest-error path instead of
        // crashing the UI thread.
        eprintln!("openpencil-desktop: spawn op-chat-intent thread failed: {err}");
        *current_chat = None;
        *current_design = None;
        op_editor_core::agent_indicators::end_if_epoch(indicator_epoch);
        return false;
    }
    true
}
