# AI-01 · models for whole-design versions

## What is shipped

Choose **Build separate versions** in the existing composer Run Settings.
There are two to four directions. Step left or right on each model row to
choose from the available catalog. An unset row follows whichever model is
selected in the composer at send time. **Reset to main model** clears all
four saved draft slots, including any hidden by a smaller count. These
choices belong to the current chat tab, not the document, application
settings or other chat tabs. They neither dirty the document nor use the
document's Undo stack. Normal document Undo/Redo still applies to landed
artwork. **Divide and conquer** continues to use a single model and its
existing 1–6 screen-worker budget. The existing Home preset and workspace
retry keep their own pinned routes.

| Surface | Explicit overrides | Unchanged behavior |
| --- | --- | --- |
| Desktop | Ready configured built-ins. If the main model is Hosted, only supported rows in the same verified Hosted session are eligible. | CLI and ACP may still be the main transport. They are not offered as explicit slots since they do not uniformly guarantee a concrete isolated model. |
| Local and managed Web | Exact daemon-owned built-ins with a main choice from that same catalog. | Browser-owned request-scoped credentials may still run the existing main model. They cannot be mixed with daemon-owned slots. Web's Hosted, legacy unqualified and local CLI/ACP routes are not explicit overrides. |
| Online | No per-version model override. A forged override is refused before applying the supplied document or opening a model call. | A versions request without overrides continues to degrade to one design. Its screen concurrency remains intact. |

Each chosen slot resolves to its own provider object, not just a model label.
Planner, generator and optional vision validation use that slot's provider
and model. Two configurations with the same model name do not alias each other.
The member's queued record reports the model, the staged record contains only a
node count, and committed root IDs come from insertion into the live document.
A removed, disabled, mismatched or foreign-session slot aborts the send without
quietly falling back to the main model.

## Internal request and control

- Shared widget entry: `AIChatHit::CycleVersionModel` / `ResetVersionModels`
  in the existing Run Settings geometry and shared click dispatcher.
  Host or test code can call `ChatState::set_version_model(slot, model_index,
  daemon)` with a row index from `available_models`. The stored identity
  is stable across reordering and resolved again on send.
- On Local/Managed Web, `POST /api/ai/standard` accepts optional positional
  `variantModels` only with `launchRoute: "variants"`. The length cannot
  exceed the clamped `variantCount`. An omitted trailing row or a `null`
  row means the main model. Each explicit element is the catalog's
  `provider` and `builtinProviderId`, plus its concrete `model`. Provider
  IDs and model IDs can contain colons: they are never split speculatively.
  Unknown fields and malformed or oversize IDs are rejected. This data
  carries no keys or endpoints and does not enlarge the browser credential
  envelope. Omit the field for old clients and screen splitting.

```json
{
  "user": "Design one 390×844 mobile dashboard for a neighborhood library",
  "launchRoute": "variants",
  "variantCount": 2,
  "provider": "codex-cli",
  "builtinProviderId": "test:azure",
  "model": "builtin:test:azure:test-azure-orchestration",
  "variantModels": [
    null,
    {
      "provider": "codex-cli",
      "builtinProviderId": "test:ember",
      "model": "test-ember-orchestration"
    }
  ]
}
```

These example identities are fixture names for two OpenAI-compatible HTTP
providers, not subprocess agents. The configured provider determines the
transport. The main request keeps its existing model picker behavior.

## Offline replay

The fixture binds two temporary loopback OpenAI-compatible model servers. Both
receive the same brief and real planner and generation requests. Only their
responses are scripted. Desktop uses the actual chat launcher, background
worker and native document pump. Web sends real HTTP requests through the
Local and Managed connection handler and verifies each SSE result against
`GET /api/mcp/document`. The same fixture covers Stop, keeping a distinct
sibling running and preserving results from a prior run. No paid provider is
used. The Online fallback is exercised in the server route test, not against
a deployed Online service.

```sh
export OP_VARIANT_MODEL_EVIDENCE_DIR="$(mktemp -d)"
cargo test --locked --offline -p op-host-services --lib variant_model_tests -- --nocapture
cargo test --locked --offline -p op-host-desktop --bin openpencil-desktop launch_variants::tests -- --nocapture
cargo test --locked --offline -p op-host-services --lib stream_member_stop_requires
cargo test --locked --offline -p op-host-web --features canvaskit --lib web_chat::tests
cargo test --locked --offline -p op-editor-core --lib variant_models::tests
cargo test --locked --offline -p op-editor-ui --lib run_settings
cargo test --locked --offline -p op-orchestrator --lib variants_run::tests
```

The model-to-result receipts print only fixture model names, member/session
identifiers, and document root IDs. The Web fixture saves `web-local.op` and
`web-managed.op` and Desktop saves `desktop-after-stop.op` only when the
evidence directory is set. Test status and those documents can be inspected
without provider credentials. The fixtures do not exercise a macOS or
Windows native window, a metered provider, or Hosted auth. The model rows
use the current shared popup with arrows, not a nested searchable dropdown.

## Public Pen comparison

The parent [Agent Team audit](agent-team-runtime.md#public-pendev-comparison)
records the signed-out Run Settings view, including the per-agent rows and
reset and their disappearance in the split mode. Pen's public guide
describes selection and reset to the main model, and that stopping the
current agent keeps completed canvas changes. There was no signed-in Pen
run for this follow-up. The public motion audit saw the separate successive
variations submenu, but did not establish its actual serial execution
rules. OpenPencil does not implement or claim that separate feature here.
[Pen AI agents and Skills](https://docs.pen.dev/core-concepts/ai-agents#generate-alternatives)
