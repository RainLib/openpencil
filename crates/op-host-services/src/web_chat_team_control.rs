//! Stop capability scoped to the initiating AI stream and its tenant.
//!
//! The membership id is a transcript correlation id, not authorization.
//! The unguessable capability travels only on the initiating SSE response,
//! never on the shared canvas stream or in a transcript.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use op_editor_core::agent_team::StopMemberRequest;
use op_orchestrator::AbortFlag;

use crate::web_canvas_server::{WebCanvasState, WebReply};

#[derive(Clone, Default)]
pub(crate) struct ActiveAiTeams(Arc<Mutex<HashMap<String, AbortFlag>>>);

pub(crate) struct ActiveTeamRun {
    registry: ActiveAiTeams,
    token: String,
}

impl Drop for ActiveTeamRun {
    fn drop(&mut self) {
        self.registry
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.token);
    }
}

impl ActiveAiTeams {
    fn open(&self, abort: &AbortFlag) -> Option<ActiveTeamRun> {
        let mut random = [0u8; 24];
        getrandom::fill(&mut random).ok()?;
        let token = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(token.clone(), abort.clone());
        Some(ActiveTeamRun {
            registry: self.clone(),
            token,
        })
    }

    pub(crate) fn stop(&self, body: &str) -> WebReply {
        let request = (body.len() <= 512)
            .then(|| serde_json::from_str::<StopMemberRequest>(body).ok())
            .flatten();
        let Some(request) = request else {
            return WebReply {
                status: "400 Bad Request",
                body: r#"{"ok":false,"error":"invalid team stop request"}"#.into(),
            };
        };
        let abort = self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&request.control_token)
            .cloned();
        if abort.is_some_and(|abort| abort.stop_member(&request.member)) {
            WebReply {
                status: "202 Accepted",
                body: r#"{"ok":true,"status":"stop_requested"}"#.into(),
            }
        } else {
            WebReply {
                status: "404 Not Found",
                body: r#"{"ok":false,"error":"team member is not active for this stream"}"#.into(),
            }
        }
    }
}

/// Keep the lease on the calling thread until the orchestration finishes.
pub(crate) fn begin(
    out: &mut dyn Write,
    state: &Mutex<WebCanvasState>,
    abort: &AbortFlag,
) -> std::io::Result<Option<ActiveTeamRun>> {
    let registry = state
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .active_ai_teams
        .clone();
    let run = registry.open(abort);
    if let Some(run) = &run {
        let payload = serde_json::json!({ "teamControl": run.token });
        out.write_all(format!("data: {payload}\n\n").as_bytes())?;
        out.flush()?;
    }
    Ok(run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::agent_team::{TeamOutcome, TeamUpdate};
    use op_editor_core::EditorState;
    use op_orchestrator::{
        CallRequest, DesignRequest, LlmChunk, LlmClient, LlmError, Progress,
        SkippedScreenshotProvider, SkippedVisionLlmClient, ValidationProviders,
    };

    struct NoProvider;

    impl LlmClient for NoProvider {
        fn call(
            &self,
            _: CallRequest,
        ) -> futures::stream::BoxStream<'static, Result<LlmChunk, LlmError>> {
            panic!("workers stopped in the queue must not call a provider");
        }
    }

    #[test]
    fn stream_member_stop_requires_the_original_tenant_and_stream_capability() {
        let teams = ActiveAiTeams::default();
        let tenant_b = ActiveAiTeams::default();
        let abort = AbortFlag::new();
        let original = teams.open(&abort).unwrap();
        let other = teams.open(&AbortFlag::new()).unwrap();
        let base = EditorState::new();
        let mut sink = op_orchestrator::variants_run::LocalVariantSink {
            state: base.clone(),
        };
        let request = DesignRequest {
            prompt: "Design a finance dashboard".into(),
            model: Some("scripted-model".into()),
            provider: None,
            design_md: None,
            concurrency: 2,
            append_context: None,
            continuation_context: None,
            validation_enabled: false,
            visual_ref_enabled: false,
            pinned_style_guide: None,
            reference_skeleton: None,
        };
        let plans =
            op_orchestrator::variants::choose_variant_style_guides(&request.prompt, None, 2);
        let providers = ValidationProviders {
            pre_validator: &crate::pre_validator::LintPreValidator,
            screenshot: &SkippedScreenshotProvider,
            vision: &SkippedVisionLlmClient,
            system_prompt: String::new(),
        };
        let mut stopped = 0;
        let result = crate::chat_runtime::block_on_anywhere(
            op_orchestrator::variants_run::run_design_variants(
                &request,
                &plans,
                &base,
                &NoProvider,
                &mut sink,
                &mut |event| {
                    let Progress::Team(event) = event else {
                        return;
                    };
                    match event.update {
                        TeamUpdate::Queued { .. } => {
                            let body = |token: &str| {
                                serde_json::to_string(&StopMemberRequest {
                                    control_token: token.to_owned(),
                                    member: event.member.clone(),
                                })
                                .unwrap()
                            };
                            assert_eq!(
                                tenant_b.stop(&body(&original.token)).status,
                                "404 Not Found"
                            );
                            assert_eq!(teams.stop(&body(&other.token)).status, "404 Not Found");
                            let reply = teams.stop(&body(&original.token));
                            assert_eq!(reply.status, "202 Accepted");
                            eprintln!("team stream stop receipt {}", reply.body);
                        }
                        TeamUpdate::Finished {
                            outcome: TeamOutcome::Stopped,
                            ..
                        } => stopped += 1,
                        _ => panic!("unstarted cancelled workers must not execute"),
                    }
                },
                &abort,
                &providers,
                None,
            ),
        );
        assert!(matches!(
            result,
            Err(op_orchestrator::OrchestratorError::Aborted)
        ));
        assert_eq!(stopped, 2);
        assert!(!abort.is_set());
    }
}
