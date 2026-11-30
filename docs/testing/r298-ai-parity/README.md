# R298 · External MCP and canvas Agent controls

[Pen's AI integration](https://docs.pen.dev/getting-started/ai-integration)
separates an external client's model from the model in the design composer.
[Pen's composer documentation](https://docs.pen.dev/core-concepts/ai-agents)
also distinguishes selecting a model, choosing reasoning effort, staging
layers, and jumping to a layer in the result.

OpenPencil keeps the existing Settings → MCP integrations. Local Desktop
HTTP handshakes assign distinct session IDs so one client's later connection
does not rename another client's writes. A request without a session still
works and uses a generic badge. This is attribution, not authentication.
Online permissions, daemon model availability and user provider setups
are unchanged.

The model arrow enables only the reasoning tiers the local provider adapter
can distinguish. In particular the Codex adapter maps Max to High, so its
menu stops at High. Selecting a tier chooses the model for this conversation
without sending or editing the draft. The layer selection is staged as
context, not as an access-control rule. Parallel Agent result links use
committed layer IDs on the active page. Hover does not select or pan. Click
reveals the real layer. A private staged result has no link, and removed
layers do not resolve to a replacement by name.

## Replay

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib mcp_live
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop mcp_integrations
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop launch_variants::tests -- --test-threads=1
node docs/testing/r298-ai-parity/replay.mjs "$wasm_package" "$scratch/wide" wide
node docs/testing/r298-ai-parity/replay.mjs "$wasm_package" "$scratch/narrow" narrow
```

The Browser replay checks the actual outgoing model and staged layer in a
disposable document, compares hover and unhover pixels, and confirms that
activation selects the reported live layer. It uses an intercepted provider
response. No signed-in Pen session or personal model credential is needed.
