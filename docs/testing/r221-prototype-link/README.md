# R221 · Canvas prototype links

Select one editable layer on a registered prototype screen with the Move
tool. Drag its blue grip to a screen in the target tray. A target shows the
document page, Frame, and authored route. A successful drop leaves a line
and a labeled destination on the canvas while the source remains selected.
The Inspector displays the same action and still owns transition settings.
With more screens than fit, scroll the tray while holding the grip.

The grip adds one **On tap → Navigate to** action on a fresh layer, or
represents the layer's one identifiable literal **On tap** push/replace.
Retargeting preserves the original verb, transition, other options, and
unrelated events. Multiple navigation actions, dynamic routes, and an
existing behaviour list without a tap route remain Inspector-only. The
canvas tray accepts other-page screens with unique identities and routes.
Same-page artwork is not a drop target in this slice. Escape, an invalid
release, focus loss, a changed source, or an unchanged destination do not
create an undo entry. The overlay is not persisted and does not enter Play.

The Inspector and ordinary chrome retain the existing Pen-aligned design.
The new grip, cord, tray, and destination marker are OpenPencil choices.
The [R141 public guest witness](../r141-prototype-canvas-reference/README.md)
did not observe a Pen connector. Its blue badge and Slides are not evidence
for this design.

## Disposable replay

Use Node 22+, Chrome, a candidate release bundle, and the matching local Web
server supplied by the build owner. The script starts two disposable daemons
and profiles per viewport from the unchanged [R141 fixture](../r141-prototype-canvas-reference/two-screen.op),
then from the actual saved bytes. No stable preview or personal file is used.

```sh
OUT="$(mktemp -d /tmp/op-r221-replay.XXXXXX)"
OPENPENCIL_REPLAY_DAEMON="$WEB_SERVER" node \
  docs/testing/r221-prototype-link/browser.mjs "$PACKAGE" "$OUT/replay"
```

The run uses trusted CDP pointer and keyboard events at **1100 × 760** and
**760 × 760**, DPR 2. It registers B then A through the R120 Inspector, sets
B's Go back action, and creates A's Navigate action only by dragging the real
grip. It checks the live cord at the pointer, the destination hover, empty,
Escape, a final release over the unrelated Page B row, the visible committed
link, repeat/no-op, and one-step Undo and Redo. It then sets Fade 800 ms in
the Inspector, taps the actual painted buttons in routed **Play** for
A → B → A, and requires the real File → Save response to be 200. The
[R141 checker](../r141-prototype-canvas-reference/verify.mjs) reads the disk
bytes and verifies unchanged artwork and the exact authored actions. A fresh
daemon and profile check the visible saved connection and replay A → B → A.

The script instruments only CanvasKit text paint to find drawn controls,
records the supplied Wasm hash and trusted inputs, and default-denies other
network traffic. It never submits a document mutation itself. It measures
the hotspot inside its independently painted Frame so the identical fill
swatch in the Inspector cannot count as artwork. It lets each actual page
click reach the daemon before selecting a layer, then verifies both the
browser selection and the daemon mirror after invalid releases. On the
narrow viewport it toggles the real sidebar and waits for it to settle
before locating the painted Pages rows.
The neutral tray image is taken in a separate, canceled drag because a
headless screenshot can interrupt pointer capture before the next move. Each
viewport directory holds screenshots, source geometry, the saved bytes,
and authoring and cold-open receipts.

The child worktree does not build the candidate. The matching build owner
can run the `prototype_link` Rust tests in
`op-editor-core`, `op-editor-ui`, and `op-host-native` (`--features gl-host`),
and the `prototype_pointer_samples` test in `op-host-web` (`--features canvaskit`).

## Integrated candidate evidence

Both widths passed the full replay on the exact same candidate used to
verify [the linked library flow](../r220-linked-web/candidate.json). The
painted distance from the hotspot edge to the grip center was 21.5 CSS px
at 1100 px and 21 CSS px at 760 px. Both saves returned 200, produced the
same `.op` bytes, and a cold profile replayed A → B → A again.
[Receipt](candidate.json).

Diagnosis also found a separate daemon selection mirror issue. One request
can carry a page change and its newly selected layer. Writing the IDs
first lost them when the page mutator reset the old selection. The server
now applies that reset first and then mirrors the new selection and anchor
without incrementing the document version. A new regression failed before
this fix and passed along with the four existing selection/save tests.

The browser evidence is for the original candidate daemon, before that
isolated server fix, not for a newly promoted release. The existing release
size gate and stable 4336 preview are unchanged.

## Same-candidate regression

The R233 replay ran both widths again with the rebuilt daemon including
the selection mirror fix. Both widths verified the same selected source
after the four canceled or invalid attempts, painted the saved link,
saved identical bytes with HTTP 200, then replayed A → B → A in new
profiles. This checks the regular browser workflow with the fix present.
The single coalesced mutation is still covered by the dedicated server
regression above, since this browser replay deliberately waits for page
selection to reach the daemon. [Same-package receipt](../r228-workspace-fidelity/front-drop.json).
