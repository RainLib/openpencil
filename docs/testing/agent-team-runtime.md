# Agent Team runtime and verification

## Support by host

| Host | Divide and conquer | Build separate versions | Member records and Stop |
| --- | --- | --- | --- |
| Desktop | The classic orchestrator groups a design plan by screen. The chosen count is a concurrency limit of 1–6, not a promise to start that many workers. The gated builtin design loop can also dispatch subagents. | 2–4 complete designs, each staged separately and landed onto the current page. Composer versions may choose a model per slot. An unset slot follows the main model. | Open a member's record in Chat to see the assignment, model, execution session and results. Stop addresses only that member. |
| Local / managed Web | The same classic orchestrator on the daemon. | The same 2–4 whole designs. Per-version choices use the daemon-owned model catalog. | The initiating Chat stream receives the roster. A member's Stop leaves the stream open for sibling results and the terminal receipt. |
| Online Web | The authorized standard AI route still divides a multi-screen plan. A request for whole versions runs one orchestration and reports the downgrade, with its screen concurrency intact. | Unavailable. Run settings dims this mode and leaves screen splitting available. | The stream receives only its own records. Member Stop requires the existing online write authorization, the same tenant and a private capability issued to the initiating stream. |

Ordinary one-worker generation does not invent team members. A screen worker
reports when it takes a real slot and when an atomic section lands. A whole
version reports its private output as staged, then provides live result IDs only
after the merge. Its inner screen workers can also report staged sections. A stopped screen can keep
earlier sections, and a completed sibling version stays on the canvas. A desktop
subagent can start its provider while another subagent's tool queue is being
drained; the editor reports a child commit only after applying that child's tool.

The chat record's session ID is an execution identifier that remains stable for
that run. It is not a provider conversation ID, a canvas cursor ID or a
cross-restart history guarantee. For CLI providers that do not expose the actual
model, the record explicitly says the provider default was used. Member records
are scoped to the originating chat turn. Stop is terminal, not pause or resume.

When a tab has team records, **Jump to latest agent team** returns to its most
recent roster without waiting for the turn to finish. The accessible record
and Stop controls use the same receipt-backed rows as pointer interaction.
[R88 baseline and replay](r88-agent-team/README.md)

## External MCP `spawn_agents`

- The unrestricted external MCP registry, including desktop's external endpoint,
  validates the published JSON-array `config` argument. It returns
  `requestStatus: accepted`, `executionStatus: not_scheduled`,
  `reason: no_external_scheduler`, a validation count, `spawned: 0`, and
  `agentIds: []`. Nothing is queued and the document is untouched. There is no
  execution status to poll. The online external catalog still omits and refuses
  this host-process tool, and the lean profile still excludes it.
- The *in-editor* desktop tool loop intercepts the same name. Its reply says
  `executionStatus: queued` and includes a real session ID with member IDs.
  The member record then proves provider start, live commits and settlement.
  Nested dispatch and a second dispatch while the queue is occupied are rejected
  without replacing an accepted batch.
- Web Standard delivers versioned `team` SSE frames. A `202` stop reply means
  `stop_requested`, not completion. The stream's `finished` receipt is the
  source of the final state. The separate `teamControl` capability is ephemeral,
  not a transcript field or shared canvas event.

## Public pen.dev comparison

The public editor at [app.pen.dev](https://app.pen.dev/) was inspected signed out.
Open the composer Run settings control and choose **2**. The count stays selected
in the open popover. Its two adjacent mode cards carry a title and a secondary
description. Select **Build separate versions** to reveal model rows and a reset
action, and switch back to **Divide and conquer** to hide them. The count control
and selected-card treatment remain visible even before an agent runs. The public
editor also shows an independent successive-variations section.

OpenPencil follows that composer order and puts a selected count above two mode
cards. Hover a count or mode to see its selectable state. On narrow chat panels
the cards stack instead of clipping. Online, the disabled mode explains that
ordinary splitting is still available. On supported hosts, version rows let you
step through the allowed model catalog and reset to the main model. The
[per-version model replay](agent-team-variant-models.md) covers the request,
authorization and cancellation boundaries. Successive variations are separate
from whole-design versions and are outside this change.

For the signed-in portion, pen.dev documents selecting an agent's conversation,
then choosing whether to stop the current agent or all agents. It says stopping
leaves completed canvas changes in place. This was not exercised with a pen.dev
account or provider. OpenPencil's corresponding path is **Stop** on the member's
Chat record, with **Stop all** on the existing composer stop control.
[pen.dev AI agents and Skills](https://docs.pen.dev/core-concepts/ai-agents#generate-alternatives)

## Repeatable verification without provider credentials

1. Open the OpenPencil editor's canvas and show its composer or Agent tab.
   Click the rocket/count control. Choose **2**, switch the two modes, hover
   enabled choices and dismiss with Escape or a click outside. Verify the
   active mode and selected count. With no explicit model choices available, the
   versions mode still shows the shared-model note. A draft
   with no selected model may still change Run settings, but it cannot send.
2. To exercise the browser UI on a clean local profile, build the `canvaskit`
   wasm feature and the web server, then serve from a scratch
   `--managed --config-root`. With Online's `variants: false` capability,
   check that the separate-versions card has no activation or hover state and
   the screen mode and 1–6 counts are still usable.
3. Run the scripted regressions below. They record fixture session IDs and
   lifecycle or stop receipts on stderr. Check that Search commits once and
   then stops, Library still commits, the silent direction has no live write,
   and the other directions land. The desktop fixture drives the actual
   editor tool queue, not an indicator. The web stop fixture rejects the
   wrong tenant and the wrong stream before accepting the owner's stop.

```sh
cargo test --locked -p op-orchestrator stopping_one_screen_worker -- --nocapture
cargo test --locked -p op-orchestrator stop_wakes_a_silent_direction -- --nocapture
cargo test --locked -p op-host-desktop sub_agent_session::tests -- --nocapture
cargo test --locked -p op-host-services stream_member_stop_requires -- --nocapture
cargo test --locked -p op-host-services external_spawn_agents_accepts -- --nocapture
cargo test --locked -p op-editor-ui run_settings_exposes_modes
cargo test --locked -p op-editor-ui team_record_toggles
```
