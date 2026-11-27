//! Sub-agent design loops for `spawn_agents` (Task 3.1).
//!
//! When the top-level design-agent loop (`OPENPENCIL_DESIGN_AGENT_LOOP`)
//! calls the `spawn_agents` tool, the host launches N scoped design
//! `ChatSession`s — one per [`op_mcp::spawn_agents_tool::SpawnSpec`] — each
//! with its own agent identity + canvas badge, scoped to its container
//! node(s), and seeded with the parent-resolved styleguide + guideline
//! content. Provider calls can overlap; tool queues drain one sub at a
//! time on the editor thread. The tool acknowledges the queue, not a
//! provider start, so the parent can keep working while the host launches.
//!
//! ## Decoupling from `chat_session::pump`
//!
//! Threading `DesktopApp` (or a `Vec<SubAgentSession>`) through
//! `chat_session::pump` would borrow `host` and the sub sessions at the
//! same time. Instead, the spawn interception is split in two:
//!
//! 1. [`chat_session::execute_tool_requests`] detects `spawn_agents`,
//!    parses the specs, and **stashes** them via [`stash_pending_spawn`]
//!    — then acks the tool. (A module-level [`Mutex`] stash; the UI is
//!    single-threaded so the lock is always uncontended.)
//! 2. `app_handler.rs`, *after* the parent `chat_session::pump`, calls
//!    [`take_pending_spawn`] → [`launch_sub_agents`] → [`pump_sub_agents`].
//!
//! Borrow-clean: each step borrows `host` and the sub `Vec` separately,
//! and [`pump_sub_agents`] `std::mem::take`s the active session out before
//! pumping so `host` and the session are never borrowed simultaneously.
//!
//! ## Nested-spawn guard
//!
//! Only the top-level loop spawns, and only one batch is admitted at a time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;

use op_ai::chat_provider::ChatRequest;
use op_editor_core::agent_team::{TeamKind, TeamOutcome, TeamUpdate};
use op_host_native::WidgetHostNative;
use op_mcp::spawn_agents_tool::SpawnSpec;
use op_orchestrator::agent_identity::assign_agent_identities_seeded;
use op_orchestrator::team::{assignment, new_team_session, TeamMember};

use op_editor_core::{agent_indicators, ChatMessage, PenNodeExt};
use op_host_services::design_agent_tools::{
    root_seed_prompt_is_continuation, root_seed_prompt_is_mobile,
};

use crate::chat_session::{self, builtin_provider_with_design_tools, ChatSession};
use crate::design_loop_indicator::{
    collect_top_level_frame_ids, register_new_frames, DesignLoopIndicator,
};
use crate::sub_agent_spawn_error::SpawnArgsError;

#[path = "sub_agent_evidence.rs"]
mod evidence;
pub(crate) use evidence::SubAgentEvidence;

/// One launched sub-agent: its scoped design `ChatSession`, its assigned
/// colour/name identity, and the canvas indicator that badges the frames
/// it builds.
///
/// `session` is an `Option` so [`pump_sub_agents`] can `std::mem::take` it
/// out, pump it against `host`, and put it back — never borrowing `host`
/// and the session at once.
///
/// The `indicator` (epoch + initial-frame snapshot) is begun **lazily**,
/// the first frame this sub becomes active. Beginning all epochs up-front
/// would be wrong: `agent_indicators::begin()` bumps a single global epoch
/// and only the latest epoch's registrations stick, so an earlier sub's
/// badges would be dropped. Sequential execution means only one sub is
/// active at a time, so only one epoch is ever live.
pub(crate) struct SubAgentSession {
    /// The scoped design turn. `None` once the turn has finished.
    pub session: Option<ChatSession>,
    /// Assigned agent identity (colour + name) for the canvas badge.
    pub identity: op_orchestrator::agent_identity::AgentIdentity,
    /// Canvas indicator — `None` until this sub becomes active (lazy
    /// epoch begin), `Some` while/after it runs.
    pub indicator: Option<DesignLoopIndicator>,
    /// Precomputed from the sub prompt and attached when the lazy epoch begins.
    pub root_seed_mobile: bool,
    /// Whether this sub's own prompt asks to continue an existing screen set —
    /// the only case in which its roots may inherit a live screen's artboard.
    pub root_seed_continuation: bool,
    /// Provider and scheduler evidence, independent of the canvas indicator.
    pub(crate) evidence: Option<SubAgentEvidence>,
}

// ---------------------------------------------------------------------------
// Pending-spawn stash (host picks it up after the parent pump)
// ---------------------------------------------------------------------------

pub(crate) struct SpawnBatch {
    pub session_id: String,
    pub specs: Vec<SpawnSpec>,
}

struct SpawnQueue {
    pending: Option<SpawnBatch>,
    active: bool,
}

static SPAWN_QUEUE: Mutex<SpawnQueue> = Mutex::new(SpawnQueue {
    pending: None,
    active: false,
});

/// Set while [`pump_sub_agents`] is pumping a sub's turn. The spawn
/// interception in `chat_session::execute_tool_requests` reads it via
/// [`nested_spawn_active`] to drop a SUB's `spawn_agents` call (only the
/// top-level loop spawns). UI-thread-only, so a plain atomic suffices.
static SUB_AGENT_ACTIVE: AtomicBool = AtomicBool::new(false);

/// True while a sub-agent turn is being pumped — used by the spawn
/// interception to refuse nested spawns.
pub(crate) fn nested_spawn_active() -> bool {
    SUB_AGENT_ACTIVE.load(Ordering::SeqCst)
}

/// Stash `specs` for the host to launch after the parent pump.
///
/// The receipt id is allocated before acknowledgement. Neither a nested
/// call nor a second parent request can overwrite an accepted batch.
pub(crate) fn stash_pending_spawn(specs: Vec<SpawnSpec>, nested: bool) -> Option<String> {
    if nested {
        return None;
    }
    let mut queue = SPAWN_QUEUE.lock().unwrap_or_else(|p| p.into_inner());
    if queue.active || queue.pending.is_some() {
        return None;
    }
    let session_id = new_team_session();
    queue.pending = Some(SpawnBatch {
        session_id: session_id.clone(),
        specs,
    });
    Some(session_id)
}

/// Take the stashed specs, if any. Called by `app_handler` each frame
/// after the parent pump.
pub(crate) fn take_pending_spawn() -> Option<SpawnBatch> {
    let mut queue = SPAWN_QUEUE.lock().unwrap_or_else(|p| p.into_inner());
    let batch = queue.pending.take()?;
    queue.active = true;
    Some(batch)
}

fn reset_spawn_queue() {
    let mut queue = SPAWN_QUEUE.lock().unwrap_or_else(|p| p.into_inner());
    queue.pending = None;
    queue.active = false;
}

// ---------------------------------------------------------------------------
// Scoped system prompt
// ---------------------------------------------------------------------------

/// Build the scoped system prompt for one sub-agent: the design-agent
/// protocol prompt, then the sub's assignment + container-node scoping,
/// then the multi-screen consistency brief (when the canvas already holds
/// screens — team mode is where chrome drift happens, each sub rebuilding
/// its own navbar), then the parent-resolved styleguide content, then each
/// resolved guideline. The sub cannot search styleguides itself, so the
/// parent passes the NAMES and we resolve the content here.
pub(crate) fn build_sub_agent_prompt(spec: &SpawnSpec, context_brief: Option<&str>) -> String {
    let mut prompt = op_ai_skills::design_agent_system_prompt().to_string();

    prompt.push_str("\n\n## Your sub-agent assignment\n\n");
    prompt.push_str(&spec.prompt);

    if !spec.container_nodes.is_empty() {
        prompt.push_str("\n\nScope: only build inside container node(s): ");
        prompt.push_str(&spec.container_nodes.join(", "));
        prompt.push('.');
    }

    if let Some(brief) = context_brief {
        prompt.push_str("\n\n## Existing canvas context\n\n");
        prompt.push_str(brief);
        prompt.push_str(
            "\nIf your container already contains shared chrome (status bar / navbar / tab \
             bar), it is FINAL - restyle its active state at most; never rebuild or duplicate \
             it. On mobile roots the standard iOS status bar is inserted by the HOST - never \
             create a status bar anywhere (any you build is deleted on the spot).",
        );
    }

    // Styleguide — resolve the parent-passed name to its markdown content.
    // Both halves of the catalogue: the name may be a `user:` id for a guide
    // the user imported from a DESIGN.md.
    if let Some(guide) = op_ai_skills::style_guide::find_style_guide(&spec.styleguide_name) {
        prompt.push_str("\n\n## Style guide\n\n");
        prompt.push_str(&guide.content);
    }

    // Guidelines — resolve each parent-passed topic to its content.
    for name in &spec.guideline_names {
        if let Some(content) = op_ai_skills::guideline_for(name) {
            prompt.push_str("\n\n## Guideline: ");
            prompt.push_str(name);
            prompt.push_str("\n\n");
            prompt.push_str(&content);
        }
    }

    op_ai_skills::append_image_self_check_scope(&mut prompt);

    prompt
}

// ---------------------------------------------------------------------------
// Launch
// ---------------------------------------------------------------------------

/// Launch one scoped design `ChatSession` + indicator per spec.
///
/// Builds a fresh design-toolset provider per sub (each gets its own tool
/// channel), assigns N distinct agent identities, and seeds
/// `agents_running = (N, N)` so the chat header shows "N/N designing…".
///
/// Indicator epochs are NOT begun here — they start lazily in
/// [`pump_sub_agents`] when each sub becomes active (sequential execution
/// keeps exactly one epoch live at a time; see [`SubAgentSession`]).
///
/// Returns the launched sessions. Subs whose provider can't be built (no
/// ready builtin model) are skipped; `agents_running` reflects the number
/// actually launched. Returns an empty `Vec` when nothing launched.
pub(crate) fn launch_sub_agents(
    host: &mut WidgetHostNative,
    batch: SpawnBatch,
    running_tab: Option<usize>,
) -> Vec<SubAgentSession> {
    let SpawnBatch { session_id, specs } = batch;
    let identities =
        assign_agent_identities_seeded(specs.len(), crate::design_loop_indicator::identity_seed());
    let mut subs = Vec::with_capacity(specs.len());

    // One consistency brief for the whole team, computed against the canvas
    // as the parent left it (its own screen(s) + the empty containers): every
    // sub sees the same screen inventory, palette, typefaces, and copyable
    // chrome node ids, so N agents converge on ONE product instead of N.
    let context_brief = op_host_services::design_context::design_context_brief(host.editor_state());
    let existing_mobile_screen = canvas_has_mobile_screen(host.editor_state());

    let model = host
        .editor_state()
        .chat
        .selected_model_entry()
        .and_then(|entry| entry.builtin_model_id())
        .map(str::to_owned);
    for (index, (spec, identity)) in specs.into_iter().zip(identities).enumerate() {
        let member = TeamMember::new(&session_id, index, TeamKind::DesktopSubAgents);
        evidence::record(
            host,
            running_tab,
            &member,
            assignment(
                &identity,
                if spec.container_nodes.is_empty() {
                    identity.name.clone()
                } else {
                    spec.container_nodes.join(", ")
                },
                vec![spec.prompt.clone()],
                model.clone(),
            ),
        );
        // A fresh provider + tool channel per sub; skip if no ready
        // builtin model is configured (same gate as the parent loop).
        let Some((provider, tool_rx)) = builtin_provider_with_design_tools(host) else {
            evidence::record(
                host,
                running_tab,
                &member,
                TeamUpdate::Finished {
                    outcome: TeamOutcome::Failed,
                    detail: Some(
                        "the selected builtin provider was not available at dispatch".into(),
                    ),
                },
            );
            continue;
        };

        let system_prompt = build_sub_agent_prompt(&spec, context_brief.as_deref());
        // Same design-turn thinking policy as the single design-agent loop:
        // reasoning models that would burn their budget on `<think>` and draw
        // nothing are forced thinking-off (see `design_turn_thinking_mode`).
        let thinking = chat_session::design_turn_thinking_mode(host);
        let effort = host.editor_state().chat.effort_level;
        let req = ChatRequest {
            system_prompt,
            user_message: spec.prompt.clone(),
            history: vec![],
            max_output_tokens: 8192,
            thinking,
            effort,
            attachments: vec![],
            model: None,
        };
        let (receipt_tx, receipt_rx) = mpsc::channel();
        let session =
            ChatSession::start_with_tools_observed(provider, req, Some(tool_rx), Some(receipt_tx));

        subs.push(SubAgentSession {
            session: Some(session),
            identity,
            indicator: None,
            root_seed_mobile: existing_mobile_screen || root_seed_prompt_is_mobile(&spec.prompt),
            root_seed_continuation: root_seed_prompt_is_continuation(&spec.prompt),
            evidence: Some(SubAgentEvidence::new(member, receipt_rx)),
        });
    }

    let n = subs.len();
    host.editor_state_mut().chat.agents_running = (n, n);
    if n == 0 {
        reset_spawn_queue();
    }
    subs
}

fn canvas_has_mobile_screen(state: &op_editor_core::EditorState) -> bool {
    state.active_children().iter().any(|node| {
        matches!(node, jian_ops_schema::node::PenNode::Frame(_))
            && node.children().is_some_and(|children| !children.is_empty())
            && node
                .width_px()
                .is_some_and(|width| (320.0..=480.0).contains(&width))
    })
}

/// Abort every sub-agent loop (MT.3 close-of-running-tab): end the active
/// sub's live indicator epoch so the canvas badge glow doesn't get stuck,
/// drop all sessions, and reset the cursor. The caller is expected to clear
/// `agents_running` on the affected tab separately (here the tab is being
/// removed, so its badge state goes away with it).
pub(crate) fn abort_all(subs: &mut Vec<SubAgentSession>, active: &mut usize) {
    if let Some(sub) = subs.get(*active) {
        if let Some(ind) = sub.indicator.as_ref() {
            agent_indicators::end_if_epoch(ind.epoch);
        }
    }
    // A spawn request can be stashed by the parent one frame before the host
    // launches it. Stop/New Chat must cancel that queued batch too, otherwise
    // it starts after the user has already ended the turn.
    reset_spawn_queue();
    SUB_AGENT_ACTIVE.store(false, Ordering::SeqCst);
    subs.clear();
    *active = 0;
}

pub(crate) fn stop_member(
    host: &mut WidgetHostNative,
    subs: &mut [SubAgentSession],
    tab: Option<usize>,
    id: &op_editor_core::agent_team::TeamMemberId,
) -> bool {
    let Some(sub) = subs.iter_mut().find(|sub| {
        sub.session.is_some()
            && sub
                .evidence
                .as_ref()
                .is_some_and(|receipt| &receipt.member.id == id)
    }) else {
        return false;
    };
    // Dropping the receiver rejects every tool request we have not already
    // applied on this thread. Earlier document commits remain untouched.
    sub.session = None;
    if let Some(indicator) = sub.indicator.take() {
        agent_indicators::end_if_epoch(indicator.epoch);
        let chat = host.editor_state_mut().chat.run_tab_mut(tab);
        if let Some(message) = chat.messages.iter_mut().rev().find(|message| {
            message.agent_name.as_deref() == Some(&sub.identity.name)
                && message.agent_color.as_deref() == Some(&sub.identity.color)
        }) {
            message.streaming = false;
        }
    }
    if let Some(receipt) = sub.evidence.as_mut() {
        receipt.stop(host, tab);
    }
    host.editor_state_mut().chat.agents_running.0 =
        subs.iter().filter(|sub| sub.session.is_some()).count();
    true
}

// ---------------------------------------------------------------------------
// Sequential pump
// ---------------------------------------------------------------------------

/// Pump the single active sub-agent (sequential execution), badge its new
/// frames, and advance when it finishes. Runs every frame from
/// `app_handler` AFTER the parent pump + `pump_indicator`.
///
/// Borrow handling: the active session is `std::mem::take`n out of the sub
/// before [`chat_session::pump`] runs against `host`, then put back — so
/// `host` and `subs[active].session` are never borrowed at the same time.
///
/// Lifecycle per frame:
/// - Pump the active sub. Its tool calls apply to the shared `EditorState`
///   via the same UI-thread path the parent uses, so canvas writes merge
///   automatically.
/// - Register any new frames under the active sub's epoch/identity (badge).
/// - When the active sub's session has finished, end its epoch and advance
///   to the next; decrement `agents_running.0`.
/// - When all subs are done, clear the `Vec`, reset `active`, set
///   `agents_running = (0, 0)`.
///
/// Returns true when anything changed (caller redraws).
pub(crate) fn pump_sub_agents(
    host: &mut WidgetHostNative,
    subs: &mut Vec<SubAgentSession>,
    active: &mut usize,
    running_tab: Option<usize>,
) -> bool {
    if subs.is_empty() {
        return false;
    }

    let mut changed = false;
    for sub in subs.iter_mut() {
        if let Some(evidence) = sub.evidence.as_mut() {
            changed |= evidence.poll_starts(host, running_tab);
        }
    }

    if *active < subs.len() {
        if subs[*active]
            .evidence
            .as_ref()
            .is_some_and(|receipt| !receipt.can_drain_tools())
        {
            return changed;
        }
        // Lazily begin this sub's indicator epoch the first frame it is
        // active. Sequential execution keeps exactly one epoch live, so an
        // earlier sub's badges aren't clobbered (see `SubAgentSession`).
        // The initial-frame snapshot is taken NOW (after prior subs
        // finished), so only THIS sub's new frames get badged.
        if subs[*active].indicator.is_none()
            && !subs[*active]
                .evidence
                .as_ref()
                .is_some_and(SubAgentEvidence::is_stopped)
        {
            let epoch = agent_indicators::begin_with_root_seed_hint(
                subs[*active].root_seed_mobile,
                subs[*active].root_seed_continuation,
            );
            let initial_frame_ids = collect_top_level_frame_ids(host.editor_state());
            let identity = subs[*active].identity.clone();
            agent_indicators::confirm_cursor_agent(epoch, &identity.color, &identity.name);
            subs[*active].indicator = Some(DesignLoopIndicator {
                epoch,
                color: identity.color.clone(),
                name: identity.name.clone(),
                initial_frame_ids,
            });
            if subs[*active].session.is_some() {
                let mut message = ChatMessage::assistant_streaming();
                message.agent_name = Some(identity.name);
                message.agent_color = Some(identity.color);
                host.editor_state_mut()
                    .chat
                    .run_tab_mut(running_tab)
                    .messages
                    .push(message);
                changed = true;
            }
        }

        // Take the active session out so `host` and the session aren't
        // borrowed simultaneously while pumping.
        let mut session = subs[*active].session.take();
        // Mark sub-agent context so a nested `spawn_agents` from this
        // sub's tool loop is refused by the interception (no recursion).
        SUB_AGENT_ACTIVE.store(true, Ordering::SeqCst);
        // Sub-agent transcript deltas bind to the same tab the parent design
        // loop started on (MT.3 session-per-tab).
        let identity = subs[*active].identity.clone();
        if let Some(indicator) = subs[*active].indicator.as_mut() {
            // The parent was pumped earlier this frame. Only the child
            // pump's own edits may acquire the child's frame badge.
            indicator.initial_frame_ids = collect_top_level_frame_ids(host.editor_state());
        }
        // Sub-agents never re-center the viewport — the parent loop's
        // one-shot fit already framed the design; zero size disables it.
        let pumped = chat_session::pump_subagent(
            host,
            &mut session,
            running_tab,
            Some((&identity.name, &identity.color)),
            subs[*active].evidence.as_mut(),
        );
        SUB_AGENT_ACTIVE.store(false, Ordering::SeqCst);
        if pumped {
            changed = true;
        }
        // Put it back (pump sets it to `None` when the turn finishes).
        subs[*active].session = session;

        // Badge any frames the active sub just created.
        if let Some(ind) = subs[*active].indicator.as_ref() {
            register_new_frames(ind, host.editor_state());
        }

        // Advance when the active sub finished its turn. Natural finish:
        // queued reveals drain gracefully before the overlay clears.
        if subs[*active].session.is_none() {
            if let Some(evidence) = subs[*active].evidence.as_mut() {
                evidence.finish(host, running_tab);
            }
            if let Some(ind) = subs[*active].indicator.as_ref() {
                agent_indicators::finish_if_epoch(ind.epoch);
            }
            *active += 1;
            // Reflect one fewer running agent in the N/M header.
            let total = host.editor_state().chat.agents_running.1;
            let remaining = subs[*active..]
                .iter()
                .filter(|sub| sub.evidence.is_none() || sub.session.is_some())
                .count();
            host.editor_state_mut().chat.agents_running = (remaining, total);
            changed = true;
        }
    }

    // All subs finished — clear and reset the counter.
    if *active >= subs.len() {
        reset_spawn_queue();
        subs.clear();
        *active = 0;
        host.editor_state_mut().chat.agents_running = (0, 0);
        changed = true;
    }

    changed
}

// ---------------------------------------------------------------------------
// Spec parsing for the interception branch
// ---------------------------------------------------------------------------

/// Parse a `spawn_agents` tool call's raw `args_json` into specs.
///
/// The model emits the tool args as a JSON object whose `config` field is
/// the agent array. `op_mcp::spawn_agents_tool::parse_spawn_config` reads
/// `config` as a JSON-string, so we normalise: extract the `config` value,
/// re-serialise an array to a string (a string value is used verbatim),
/// and dispatch into the shared validator.
pub(crate) fn parse_spawn_args(args_json: &str) -> Result<Vec<SpawnSpec>, SpawnArgsError> {
    use std::collections::BTreeMap;

    // `serde_json` and `op-mcp` belong to crates this pass does not own, so
    // their messages ride along as text.
    let value: serde_json::Value = serde_json::from_str(args_json.trim())
        .map_err(|e| SpawnArgsError::NotJson(e.to_string()))?;

    let config = value.get("config").ok_or(SpawnArgsError::MissingConfig)?;

    let config_str = match config {
        // Already a JSON-string of the array — use verbatim.
        serde_json::Value::String(s) => s.clone(),
        // An array/object — re-serialise to the string form the
        // validator expects.
        other => other.to_string(),
    };

    let mut args = BTreeMap::new();
    args.insert("config".to_string(), config_str);
    op_mcp::spawn_agents_tool::parse_spawn_config(&args).map_err(SpawnArgsError::Invalid)
}

#[cfg(test)]
#[path = "sub_agent_session_tests.rs"]
mod tests;
