//! Exact daemon model routes for whole-design versions. The caller may only
//! name models already advertised by this daemon, never an endpoint or key.

use std::sync::{Arc, Mutex};

use op_ai::chat_provider::ChatProvider;
use op_editor_core::chat::BuiltinVariantModel;
use op_editor_core::{EditorState, LaunchRoute};
use serde_json::Value;

use super::model_selection::selected_model_id;
use super::WebStandardTurnRequest;
use crate::design_variants::VariantModelBackend;
use crate::web_canvas_server::WebCanvasState;

pub(super) fn parse(
    value: Option<&Value>,
    route: LaunchRoute,
) -> Option<Vec<Option<BuiltinVariantModel>>> {
    let Some(value) = value else {
        return Some(Vec::new());
    };
    let count = usize::from(route.variant_count()?);
    let slots = value.as_array()?;
    if slots.len() > count {
        return None;
    }
    slots
        .iter()
        .map(|slot| {
            if slot.is_null() {
                return Some(None);
            }
            let model: BuiltinVariantModel = serde_json::from_value(slot.clone()).ok()?;
            model.is_well_formed().then_some(Some(model))
        })
        .collect()
}

pub(super) struct ResolvedVersions {
    pub main_model: String,
    pub main_provider: Box<dyn ChatProvider>,
    pub slots: Vec<Option<VariantModelBackend>>,
}

#[derive(Debug)]
pub(super) enum VariantModelError {
    Online,
    Unavailable,
    SequentialUnavailable,
}

impl std::fmt::Display for VariantModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Online => "Per-version models are not available on this server.",
            Self::Unavailable => "A version model is unavailable in this session. Choose another model or reset to the main model.",
            Self::SequentialUnavailable => "Sequential exploration requires local daemon-owned OpenAI-compatible loopback models.",
        })
    }
}

pub(super) fn resolve(
    state: &Mutex<WebCanvasState>,
    req: &WebStandardTurnRequest,
) -> Result<Option<ResolvedVersions>, VariantModelError> {
    let serial = req.launch_route.is_sequential_variants();
    if !serial && !req.variant_models.iter().any(Option::is_some) {
        return Ok(None);
    }
    let state = state.lock().unwrap_or_else(|p| p.into_inner());
    if !state.mode.allows_design_variants() {
        return Err(if serial {
            VariantModelError::SequentialUnavailable
        } else {
            VariantModelError::Online
        });
    }
    let unavailable = || {
        if serial {
            VariantModelError::SequentialUnavailable
        } else {
            VariantModelError::Unavailable
        }
    };
    // The existing transient browser credential authorizes exactly one
    // model. It does not grant authority to mix in server-owned routes.
    if req.transient_builtin.is_some() || req.ai.transient_builtin.is_some() {
        return Err(unavailable());
    }
    let main = BuiltinVariantModel {
        provider: req.ai.provider.ok_or_else(unavailable)?.wire_id().into(),
        builtin_provider_id: req.ai.builtin_provider_id.clone().ok_or_else(unavailable)?,
        model: selected_model_id(&req.ai, &state.editor).ok_or_else(unavailable)?,
    };
    let main_provider = resolve_builtin(&state.editor, &main, serial).ok_or_else(unavailable)?;
    let slots = req
        .variant_models
        .iter()
        .map(|choice| {
            choice
                .as_ref()
                .map(|target| {
                    let provider =
                        resolve_builtin(&state.editor, target, serial).ok_or_else(unavailable)?;
                    Ok(VariantModelBackend {
                        model: target.model.clone(),
                        provider: Arc::from(provider),
                    })
                })
                .transpose()
        })
        .collect::<Result<_, VariantModelError>>()?;
    Ok(Some(ResolvedVersions {
        main_model: main.model,
        main_provider,
        slots,
    }))
}

fn resolve_builtin(
    editor: &EditorState,
    target: &BuiltinVariantModel,
    serial: bool,
) -> Option<Box<dyn ChatProvider>> {
    if !target.is_well_formed() {
        return None;
    }
    let mut matching = editor
        .editor_ui
        .agent_settings
        .builtin_agents
        .iter()
        .filter(|agent| agent.id == target.builtin_provider_id);
    let agent = matching.next()?;
    if matching.next().is_some()
        || crate::web_credentials::browser_owns_builtin_agent(agent)
        || !agent.ready()
        || agent.kind.model_provider().wire_id() != target.provider
        || !agent.has_model(&target.model)
    {
        return None;
    }
    if serial {
        let provider =
            crate::chat_builtin_http::ConfiguredBuiltinProvider::for_sequential_exploration(
                agent,
                &target.model,
            )?;
        Some(Box::new(provider))
    } else {
        crate::ai_proxy::web_provider_for_agent(agent, &target.model)
    }
}
