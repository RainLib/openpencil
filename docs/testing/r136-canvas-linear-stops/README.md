# R136 · On-canvas Linear color stops

Opening the first Linear Fill editor on the single editable Path exposes the
guide and its actual colored stops. Legacy angle-only fills use their centered
line. Placed Linear fills use their authored guide and sample the actual
box-projected shader. Drag a colored grip to change its offset. Hover the
topmost painted Path interior to preview
the projected fraction, then press to insert that sampled color and optionally
drag it before release. There are no new white endpoint or midpoint grips.

At 100% the local 68 × 22 R122 witness runs between Path-local `(0,11)` and
`(68,11)`. Grips sit 18 CSS px normal to that line, with a 7 CSS px hit radius.
The guide has no independent gesture. Outside the painted Path only the actual
colored circles accept a gradient edit. A 13.25 CSS px horizontal grip drag
moves the stop by `13.25/68`, not the Inspector rail’s `19%`. One midpoint
press and 13 CSS px of horizontal
travel starts with interpolated `#7173b2` and lands at `47/68`, independent of
orthogonal travel. The active stop moves and the actual fill updates while held.
The Inspector’s readout, percent snapping on its rail, and R133 stop picker
format, focus and Escape paths retain their existing behavior.

This slice uses the existing authored stop list and selected-gradient session.
Canvas insertion/drag is provisional until release. Escape during the gesture,
loss of ownership, or window blur cancels the gesture, including the inserted
stop, without a history entry. A stationary click on the Path inserts once.
A stationary grip press only activates it. One Undo restores the prior list,
and Redo restores the same unquantized floats. Hover, row focus, and grips
are not file fields. Only the first fill’s stops change. The existing native
and Web selection paths still own handle, modified clicks, transform and
higher-panel interactions. Explicit Inspector fold clears the overlay without
changing selection or reopening the panel. The baseline empty-canvas policy of
the existing R127 Inspector remains separate.

Scope is the Linear first fill on a single, editable,
unrotated, unflipped Path with an open, visible Design Inspector. The shared
pipeline resolves the actual Scene bounds and rectangular ancestor clipping.
It declines locked, hidden, nonpainted, transformed or arbitrary-mask scopes,
unsupported/nonliteral colors and invalid or wholly transparent ramps. Other
fill types, keyboard dragging, transformed Path geometry, touch and token
authoring are outside this slice. The case with a second, unedited backing fill
is included in the replay so it cannot pass by rewriting the fill stack.

## What this does not solve

Pen’s R135 default witness uses a top-edge pose. R137 enabled that authored
guide without migrating any legacy fills. On a non-square box the authored
guide coordinates and shader line are not interchangeable. The shared overlay
now uses the former for anchors and the latter to sample paint and update stop
offsets. This does not establish Pen’s off-axis grip or pointer parity, and
does not move the two white endpoints. See [R135’s source audit](../r135-gradient-handles/source-audit.md).

## Reproduce with the coordinator’s fixed build

Run from the repository root after integrating this change. Use the matching
already-built package and Web server binary. `REPLAY_ROOT` may exist, but the
replay output directory must be new. Node 22+ and Chrome are required. Set
`OPENPENCIL_CHROME_BIN` if Chrome is not at one of the harness’s default paths.

```sh
REPLAY_ROOT="$(mktemp -d /tmp/op-r136.XXXXXX)"
node docs/testing/r136-canvas-linear-stops/replay.mjs "$REPLAY_ROOT/check" \
  "$INTEGRATED_PACKAGE" "$FIXED_WEB_SERVER"
```

An optional `wide` or `narrow` selects a single lane. Pass `both placed` to
replay the same Path with the R135 top-edge authored guide. Both default lanes
use real trusted mouse and key input at 1100×760 and 760×760, DPR 2, 100% camera.
The server binds a fresh loopback port with an isolated config and a disposable
copy of the fixture. Chrome uses a fresh profile, retains no external clipboard,
and admits only explicitly allowed scratch-server routes. The replay registers
against the teal/blue R122 marks and samples unaffected interior pixels, grip
colors and guide pixels before, during and after real gestures. It checks exact
serialized colors and offsets where the registration is exact. The interior
press allows half a CSS pixel of camera/compatibility registration uncertainty
and verifies the color from the actual sampled offset. It checks that held
previews did not publish a committed edit, one Undo and Redo, R133 Tab/Escape,
modal priority, explicit fold, and the whole authored project except the edited
stops. It then uses **File → Save** and a fresh browser/server to check authored
values and actual paint after cold reopen. Per-lane receipts include artifact
hashes, trusted input coordinates, pixel samples, exact stop offsets and saved
`.op` bytes.

Focused Rust targets for the coordinator’s existing fixed build directory are
`cargo test --locked -p op-editor-core primary_gradient` and
`cargo test --locked -p op-editor-ui widgets::primary_gradient`. The former
pins transaction, rail/canvas distinctions, sampling and save/load. The latter
uses the real R122 Path and scene to test projection/hits, cancellation,
Inspector/modal ownership and transformed/hidden/locked ancestors. No Cargo,
Wasm build or live browser run was performed in this child.
