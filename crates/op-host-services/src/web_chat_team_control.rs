//! Stop capability scoped to the initiating AI stream and its tenant.
//!
//! The membership id is a transcript correlation id, not authorization.
//! The unguessable capability travels only on the initiating SSE response,
//! never on the shared canvas stream or in a transcript.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use op_editor_core::agent_team::{StopMemberRequest, StopRunRequest, TeamMemberId};
use op_orchestrator::AbortFlag;

use crate::web_canvas_server::{WebCanvasState, WebReply};

#[derive(Clone, Default)]
pub(crate) struct ActiveAiTeams(Arc<Mutex<HashMap<String, ActiveRun>>>);

#[derive(Clone)]
struct ActiveRun {
    abort: AbortFlag,
    allow_run_stop: bool,
}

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
    fn open(&self, abort: &AbortFlag, allow_run_stop: bool) -> Option<ActiveTeamRun> {
        let mut random = [0u8; 24];
        getrandom::fill(&mut random).ok()?;
        let token = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                token.clone(),
                ActiveRun {
                    abort: abort.clone(),
                    allow_run_stop,
                },
            );
        Some(ActiveTeamRun {
            registry: self.clone(),
            token,
        })
    }

    pub(crate) fn stop(&self, body: &str) -> WebReply {
        let parse = || -> Option<(String, Option<TeamMemberId>)> {
            if body.len() > 512 {
                return None;
            }
            if let Ok(member) = serde_json::from_str::<StopMemberRequest>(body) {
                return Some((member.control_token, Some(member.member)));
            }
            let run = serde_json::from_str::<StopRunRequest>(body).ok()?;
            Some((run.control_token, None))
        };
        let Some((token, member)) = parse() else {
            return WebReply {
                status: "400 Bad Request",
                body: r#"{"ok":false,"error":"invalid team stop request"}"#.into(),
            };
        };
        let run = self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&token)
            .cloned();
        if run.is_some_and(|run| match member {
            Some(member) => run.abort.stop_member(&member),
            None if run.allow_run_stop => {
                run.abort.set();
                true
            }
            None => false,
        }) {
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
    allow_run_stop: bool,
) -> std::io::Result<Option<ActiveTeamRun>> {
    let registry = state
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .active_ai_teams
        .clone();
    let run = registry.open(abort, allow_run_stop);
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
    fn whole_run_stop_requires_a_serial_lease_in_the_same_tenant() {
        let teams = ActiveAiTeams::default();
        let other_tenant = ActiveAiTeams::default();
        let serial_abort = AbortFlag::new();
        let parallel_abort = AbortFlag::new();
        let serial = teams.open(&serial_abort, true).unwrap();
        let parallel = teams.open(&parallel_abort, false).unwrap();
        let body =
            |token: &str| serde_json::json!({ "controlToken": token, "scope": "run" }).to_string();

        assert_eq!(
            other_tenant.stop(&body(&serial.token)).status,
            "404 Not Found"
        );
        assert_eq!(teams.stop(&body(&parallel.token)).status, "404 Not Found");
        assert!(!serial_abort.is_set() && !parallel_abort.is_set());
        let request = body(&serial.token);
        assert_eq!(teams.stop(&request).status, "202 Accepted");
        assert!(serial_abort.is_set() && !parallel_abort.is_set());
        drop(serial);
        assert_eq!(teams.stop(&request).status, "404 Not Found");
    }

    #[test]
    fn stream_member_stop_requires_the_original_tenant_and_stream_capability() {
        let teams = ActiveAiTeams::default();
        let tenant_b = ActiveAiTeams::default();
        let abort = AbortFlag::new();
        let original = teams.open(&abort, false).unwrap();
        let other = teams.open(&AbortFlag::new(), false).unwrap();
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
