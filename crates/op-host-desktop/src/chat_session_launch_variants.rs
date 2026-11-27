//! The pinned [`op_editor_core::LaunchRoute::Variants`] turn: Studio's
//! "3 directions" send. One brief becomes N complete orchestrator runs,
//! concurrently, each pinned to a different style guide, landing side by
//! side on the page. Every provider kind (CLI, builtin API key, ACP) and
//! every model tier takes this same orchestrator path — there is no raw
//! variant path a weak model could fall into.
//!
//! Declared as a `#[path]` child of `chat_session_launch`, like the
//! refine turn beside it.

use std::sync::Arc;

use op_ai::chat_provider::ChatProvider;
use op_editor_core::chat::VariantModelChoice;
use op_editor_core::LaunchRoute;
use op_host_native::WidgetHostNative;
use op_host_services::chat_provider_llm::ChatProviderLlmClient;
use op_host_services::design_variants::{localize_variant_plans, VariantModelBackend};
use op_orchestrator::variants::choose_variant_style_guides;

use super::launch_design::stamp_design_turn_scenario;
use super::providers::{provider_for_hosted_selection_with, selected_builtin_agent_config};
use super::{
    clear_fresh_starter_frame_for_design, prepare_design_request_and_snapshot,
    provider_for_selected_model, selected_cli_model_id, stash_design_request_for_retry,
};
use crate::chat_session::ChatSession;
use op_editor_host_core::design::DesignSession;

/// Launch a variants turn for `count` directions. Returns `false` (and
/// launches nothing) when the selected agent has no provider bridge — the
/// caller then falls through to the ordinary routes, whose honest-error
/// paths explain the missing agent.
pub(super) fn launch_variants_turn(
    host: &mut WidgetHostNative,
    user_text: &str,
    count: u8,
    composer_versions: bool,
    current_chat: &mut Option<ChatSession>,
    current_design: &mut Option<DesignSession>,
) -> bool {
    let count = LaunchRoute::Variants(count)
        .variant_count()
        .unwrap_or(count);
    let choices = if composer_versions {
        host.editor_state().chat.version_models(count)
    } else {
        &[]
    };
    let Some(provider) = provider_for_selected_model(host) else {
        if choices.iter().any(Option::is_some) {
            return reject_turn(host, current_chat, current_design);
        }
        return false;
    };
    let hosted_session_epoch = provider.hosted_session_epoch();
    // Resolve every explicit slot before any document preparation or
    // worker dispatch. A removed route must never run on the main model.
    let Some(models) = resolve_version_models(host.editor_state(), choices, hosted_session_epoch)
    else {
        return reject_turn(host, current_chat, current_design);
    };
    stamp_design_turn_scenario(host.editor_state_mut(), user_text);
    crate::chat_session::finalize_design_session_if_needed(host, current_chat, "teardown-backstop");
    *current_chat = None;
    let provider_arc: Arc<dyn ChatProvider> = Arc::from(provider);
    let llm =
        ChatProviderLlmClient::new(provider_arc.clone()).with_model(selected_cli_model_id(host));
    if crate::chat_session::allow_ai_bulk_write(host)
        && clear_fresh_starter_frame_for_design(host.editor_state_mut())
    {
        host.mark_editor_state_dirty();
    }
    let (request, initial_state) =
        prepare_design_request_and_snapshot(host, user_text.to_string(), None);
    // The old manual section-retry path knows only a single main model
    // and live node ids. Do not send a staged section through that path.
    if !models.iter().any(Option::is_some) {
        stash_design_request_for_retry(host, &request);
    }
    // Reference screenshots feed one design's skeleton extraction; a
    // variants run has no single skeleton to feed, so the staged
    // attachments are consumed here rather than leaking into the next send.
    host.editor_state_mut().chat.pending_attachments.clear();

    let locale = host.editor_state().editor_ui.locale;
    let mut plans = choose_variant_style_guides(
        &request.prompt,
        request.pinned_style_guide.as_deref(),
        count as usize,
    );
    localize_variant_plans(&mut plans, locale);
    {
        let workspace = &mut host.editor_state_mut().editor_ui.workspace;
        if workspace.active {
            workspace.begin_variants(count);
        }
    }
    host.mark_editor_state_dirty();
    *current_design = Some(
        op_host_services::design_variants::start_variants(
            llm,
            request,
            plans,
            initial_state,
            Some(provider_arc),
            models,
        )
        .with_hosted_session_epoch(hosted_session_epoch),
    );
    true
}

fn resolve_version_models(
    state: &op_editor_core::EditorState,
    choices: &[Option<VariantModelChoice>],
    main_epoch: Option<u64>,
) -> Option<Vec<Option<VariantModelBackend>>> {
    choices.iter().map(|choice| {
        let Some(choice) = choice else { return Some(None) };
        let entry = state.chat.version_model_entry(choice, false)?;
        let (model, provider): (_, Box<dyn ChatProvider>) = match choice {
            VariantModelChoice::Local(target) if main_epoch.is_none() => {
                let config = selected_builtin_agent_config(state, entry)?;
                if config.kind.model_provider() != entry.provider {
                    return None;
                }
                let provider = op_host_services::chat_builtin_http::ConfiguredBuiltinProvider::from_builtin_agent(&config)?;
                (target.model.clone(), Box::new(provider))
            }
            VariantModelChoice::Hosted(_) if main_epoch.is_some() => {
                let provider = provider_for_hosted_selection_with(state, entry, |route| {
                    op_host_services::hosted_models::provider_for_route(route).ok()
                })?;
                if provider.hosted_session_epoch() != main_epoch
                    || !op_host_services::hosted_models::session_epoch_is_current(main_epoch)
                {
                    return None;
                }
                (entry.hosted.as_ref()?.model_id().to_owned(), provider)
            }
            _ => return None,
        };
        Some(Some(VariantModelBackend { model, provider: Arc::from(provider) }))
    }).collect()
}

fn reject_turn(
    host: &mut WidgetHostNative,
    current_chat: &mut Option<ChatSession>,
    current_design: &mut Option<DesignSession>,
) -> bool {
    crate::chat_session::finalize_design_session_if_needed(host, current_chat, "teardown-backstop");
    *current_chat = None;
    *current_design = None;
    let chat = &mut host.editor_state_mut().chat;
    if let Some(msg) = chat.messages.last_mut() {
        msg.content = "error: A version model is unavailable in this session. Choose another model or reset to the main model.".into();
        msg.streaming = false;
    }
    chat.pending_attachments.clear();
    host.mark_editor_state_dirty();
    true
}

#[cfg(test)]
#[path = "chat_session_launch_variant_model_tests.rs"]
mod tests;
