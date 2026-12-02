# R127 · Primary Linear Gradient Inspector

The first editable Linear fill now has a live gradient thumbnail and a stop
popover. The source of the geometry and the scoped interaction contract is
the [R124 comparison](../r124-gradient-inspector/README.md). The popup is
264 × 233 CSS px for two stops, 261 px high for three, and sits 4 px to the
left of the Inspector, vertically centered on **OpenPencil's** Fill entry.
The anchor follows the real inspector row rather than a Pen screen coordinate.
The nested color editor is 226 × 298 CSS px and aligns with its stop swatch.

Position, hex and opacity are real stop fields. Enter commits and keeps the
popup. Tab and Shift+Tab traverse its fields, including the measured
hex ↔ opacity pair. The rail click interpolates and inserts at the pointer.
The Stops plus inserts at the midpoint of the widest existing span. Dragging
captures the original stop even when row order changes and repaints the Path
before release. In the measured rail-click → drag sequence, one Undo removes
the inserted stop and restores the original paint. Distinct text edits and
plus insertions each get their own undo entry.

Escape dismisses the nested editor first and returns focus to its swatch.
Escape on an uncommitted main draft discards it and closes the popover,
retaining the layer. Empty canvas preserves the open editor and selection.
Clicking the Inspector name closes the popup and focuses that field on the
same press. Other layer hits still use normal selection dispatch.

### Scope

Native and browser hosts share the geometry, painting, hit-testing, drafts,
and gesture implementation. The existing angle editing, blend, fill-type
conversion, secondary fill rows, and Radial/Image/Shader controls remain.
Angular/Mesh in the gradient subtype menu are shown as unavailable there.
Touch Inspector and non-direct instance fill presentations keep their
legacy editing surfaces. No importer, document format or renderer changes.

Opacity uses the canonical stop alpha byte, and changing RGB preserves it.
Alpha editing, palette gestures and isolated handle-drag undo are product
behavior, not claims of exact Pen parity. Canvas handles, the reference
picker's alternate color formats and eyedropper are outside this slice.

### Integration verification

Use the coordinator's single existing Cargo target from the integration
worktree. The child is source and replay only. No Rust suite, new app build
or R127 candidate browser run was performed in the child.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core primary_gradient
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui primary_gradient
cargo check --locked -p op-host-native
cargo check --locked --target wasm32-unknown-unknown -p op-host-web --no-default-features --features web
```

Then point the replay at the integration package and web-server binary.
The replay rejects the unchanged R122 wasm. Use the existing R122 replay for
old-product and public Pen evidence.

```sh
OUT="$(mktemp -d /tmp/op-r127-replay.XXXXXX)"
node docs/testing/r127-primary-gradient-inspector/replay.mjs "$OUT" \
  "$R127_VERIFIED_PACKAGE" "$R127_WEB_SERVER"
```

This drives the real R122 `editable.op` Path at 1100 × 760 and 760 × 760,
both DPR 2. It uses a temp file, throwaway port and profile, and admits only
static UI GETs. The replay checks visible paint during the held drag, the
two-row layout after single Undo, live entry colors, Tab and Shift+Tab edits,
the nested RGB field, discarded drafts, and the outside-click distinction.
Stage PNGs and machine-readable receipts go only to `OUT`.
