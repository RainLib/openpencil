# R90 · Slides rail insertion and landing

## What the live comparison showed

On 2026-11-28, both 2× Chrome 158.0.8127.37 viewports loaded the same anonymous [Pen editor](https://app.pen.dev/) build, identified by its delivered `page-de931e5f62c3b46b.js` entry. Each lane started from a new `untitled.pen`, went offline before creating any shapes, and made the R48 A/C/B deck with the public editor's actual Frame and Inspector controls. The OpenPencil lanes used copies of [the same synthetic deck](../r48-deck-fallback/east.op), an ephemeral loopback daemon and the [R85–R88 release bundle](../r85-r88-release/README.md), `11801aa5b55b491cb3759dbb1c8c850e49f31d8e03853de439bb3f5674ee7c3a`.

The tester selected C, pressed the center of A, then moved the mouse through eight real held-button steps to 37 CSS px below C's midpoint. The compositor screenshots and DOM order were recorded separately. Both widths, 1298×1029 and 820×900, produced the same comparison.

| Phase | Public Pen in the observed build | OpenPencil before R90 |
| --- | --- | --- |
| Before and pressed | A/C/B, selected C, neutral A. Press changes A's edge sample from RGB 35/34/37 to 49/49/51 without selecting it. | Same order, selection and sampled A tones. |
| Held past C's midpoint | Solid thumbnails in their original slots, no full-width insertion mark. | Still paints A/C/B, but washes A at its original slot from RGB 242/114/100 to 109/65/61. The 353 px blue stroke is below C at y481.5. The preview does not reach the file actor. |
| First capture after release | A/C/B with solid thumbnails. No reorder or landing motion could be sampled. | Already paints solid C/A/B with the marker gone. The swap is abrupt. The later actor read confirms C/A/B, and one Undo restores the original document. |

The first screenshot request brackets an asynchronous compositor sample and is not a frame-exact latency measurement. The tracked [pixel receipts](baseline.json) include the bracket, samples, and trusted input counts. Badge, left-edge, and already-selected-row starts were also tried in both Pen lanes, with no observed reordering or insertion mark. This does **not** establish how an online, authenticated, desktop, physical touch, or different Pen build reorders slides. R60 and R77 had already tested the anonymous negative case. Their historical bundles were not required to have this same Pen build fingerprint. No Pen code, UI assets, or private documents were copied.

The old product also drew the insertion stroke outside the list. Both widths committed a drag released far into the canvas, even with no last move there, and committed after Escape had cleared the selected C. Crossing the threshold and returning to A instead clicked it. The baseline replay checks the published document after each observed mutation and rewinds before the next gesture.

## Product change

The real selectable drop uses the existing board midpoint rule. While held over a valid slot, the rail paints the prospective order, including the moved board's own ghosted thumbnail and a line immediately above its destination. The canonical order, selection and accessibility tree do not change while held. There is no geometry snap on a valid release because the rows are already drawn in their final slots. Only the landed row resolves from the ghost tint to solid over 120 ms. Reduced motion skips this landing cue and immediately paints the committed row solid.

Coming back into the list can restore the projection after an excursion. Release outside the scroll band, on the footer or scrollbar, at the original position, or after Escape cannot commit or select another row. The Web release uses the actual mouseup point. Undo still uses one document command, and the active page's existing ordering keeps annotations in their relative order with no authored geometry changes. Page and document identity guard the transient state. The established Play entry clears it and a stage release cannot commit an editor reorder.

## Replay on the fixed bundle

From the repository root, point at a readable built daemon and the directory containing the actual `op_host_web_bg.wasm`. The replay uses fresh profiles and managed loopback ports with disposable file copies. It does not use the running preview or its fixture.

```sh
run=$(mktemp -d "${TMPDIR:-/tmp}/op-r90.XXXXXX")
r90=docs/testing/r90-slides-reorder
export OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/target/release/op-host-web-server
after=/absolute/path/to/target/web-package

for size in wide narrow; do
  node docs/testing/r69-slides-framing/pen-reference.mjs "$run/pen-$size" "$size" original --r90
  node "$r90/replay.mjs" "$after" "$run/after-$size" "$size" normal candidate
  node "$r90/replay.mjs" "$after" "$run/reduced-$size" "$size" reduce candidate
done
node "$r90/measure.mjs" candidate "$run/after-wide" "$run/after-narrow" \
  "$run/reduced-wide" "$run/reduced-narrow" > "$run/candidate.json"
```

For the old lanes, run `replay.mjs` with the baseline bundle, `normal baseline`, and an unused `before-$size` directory. Pass `baseline` to `measure.mjs` with both Pen outputs and both old product outputs. The public editor may update, so recheck `editorAsset` before comparing its timing or behavior as the same build.

The R77 analyzer accepts `--projected-reorder` for a new R90 bundle. It measures the ghost in the destination and checks selected C at its projected position during the hold. The historical flags and receipts still check the historical ghost geometry. The Rust additions cover projected mixed-aspect painting and clipping, same-slot and off-list cancellation, stale revision and stage rejection, real mouseup coordinates, Escape, one-step Undo, interleaved non-slide siblings, and reduced-motion landing. For the fixed integration worktree the focused filters are `op-editor-ui --lib slides_panel`, `op-editor-ui --lib deck_boards`, `op-host-web --features canvaskit --lib slides_panel` and the existing `op-host-native --features gl-host,bundled-design-fonts --test r60_slides_rail`.

The fixed integration package passed all four Chrome lanes, including the wide and narrow reduced-motion runs. While held, the image order visibly projects C/A/B, but the actor and accessible row order remain A/C/B. Release commits C/A/B and one Undo restores A/C/B. All 16 observed cancellation cases preserved C and the entire authored document, and the tested Play entry and exit left the file untouched. The normal run traces bracket the landing rather than claiming frame-exact latency. [Wide](evidence/wide-normal.json) · [Narrow](evidence/narrow-normal.json) · [Wide reduced](evidence/wide-reduce.json) · [Narrow reduced](evidence/narrow-reduce.json)
