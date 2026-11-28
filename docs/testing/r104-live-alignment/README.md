# R104 · Move alignment uses live text boxes

The six Move Inspector commands now include root text in Auto width and Auto height. They use the scene's resolved bounds before moving anything, so right, middle and bottom also work when those axes are not authored. A command edits only position and leaves the automatic dimensions absent. The already verified fixed-box and single-Path paths are unchanged. The old toolbar remains usable when the Inspector is collapsed, and context distribution uses the same resolved geometry when automatic text is selected.

## Pen and old package

Two fresh anonymous Pen windows, 1298 × 1029 and 820 × 900, DPR 2, were disconnected before authoring the rectangle and a plain 16 px text layer. There were 313 trusted events per window. Both Auto width and Auto height showed the same six Inspector controls at y=129, with pointer focus, real translation in all directions, the Tab order and one Undo per action. See the Pen [wide receipt](pen-wide.json) and [narrow receipt](pen-narrow.json).

| Wide, document pixels | Approached boundary | Old OpenPencil R99–R101 outcome |
| --- | --- | --- |
| Auto width, Align right | Right edge of the text box | Rectangle stayed X=−117 and text drifted X=23→13 |
| Auto height, Align right | Authored text width 68 | Horizontal result already correct, but on the floating rail |
| Auto height, Align bottom | Current wrapped height | Rectangle used the text's origin rather than its bottom edge and landed 38 px too high |

The original OpenPencil package had no named Move row for these selections and changed 38,472 physical pixels in the legacy rail band. Real `Fixed size` followed by Undo verified each actual layout size without leaving authored changes. The new replay tests centers and all edges against that size. This is alignment to the real current box, not yet equal text metrics between products. The cold Pen auto-width box was 138 × 22 and the current Web layout was 167 × 21. The [R105 typography probe](../r105-auto-width-audit/README.md) splits layout estimation from font resolution, including the loaded Inter control.

[Pen Inspector](pen-controls.png) · [OpenPencil before](openpencil-before.png) · [OpenPencil after](openpencil-after.png). The OpenPencil fixture keeps an additional ellipse for distribution and closes the sidebar during alignment, so these full frames are not pixel-diff pairs. The tested alignment row starts at 129 CSS px and is 24 px high in both products. Typography, selection outlines and the untested Inspector sections are not 1:1.

## Final Web candidate

Source `2b79d9c5a` with Jian `18bf67767e4ea8282ab1f774bb7931d376003743`. The production Wasm SHA-256 is `9964b1bba8a29bd2823d9a4cbb615b15fb100cd71f035b6f16275a2e337109d7`, with 6,246,576 gzip bytes against the existing 6 MiB gate and zero `env.*` imports. There was one fixed Cargo `target` and one staged package.

| Replay | 820 × 900 at DPR 2 | 1298 × 1029 at DPR 2 |
| --- | --- | --- |
| Auto width | 95 trusted events | 95 trusted events |
| Auto height | 127 trusted events | 127 trusted events |

All four lanes had zero changed pixels in the old rail band. Real pointer and Tab/Enter alignment, a repeated no-op, the collapsed Inspector fallback, both layer-menu distribution axes, and one Undo per action passed. The Auto height lanes changed Width from 68 to 180 before alignment, and all four lanes saved through the real File menu and reopened with their authored automatic axes intact. A pre-final run exposed an unrelated empty `children` field written by nested lookup after vertical distribution. The final replay compares the entire document and confirms the root update writes only the changed coordinate. See the [before and after receipts](web-receipts.json).

The same Wasm passed the R95 dual-width alignment regression, with 124 trusted events each, R100 fixed zoom stops, Fit, anchors and extreme zoom reproduction, and R99 model selection in four empty/saved-model lanes without AI requests. R101 preserved 67 exact matches out of 68 swatches at both zoom stops and display DPRs, with a maximum error of one channel code. Three R15 Play replays with the same Wasm and an observation wrapper over the CanvasKit bridge found at most one submission per animation frame and no submissions once Play was closed. These checks did not use the live project.

The existing loopback preview on port 4310 now serves the tested package. A fresh Chrome profile fetched the exact Wasm and rendered the Move editor, both bridge modules match the staged digests, and the bound `.op` hash is unchanged. The daemon did not restart and there is no spare staged package. See the [preview receipt](preview.json).

The same source passed the release core alignment tests (21), the core viewport regression (10), the shared Move and Path tests (5 and 4), and the native host test that clicks Move Align right for each automatic text mode and undoes it. Native Skia also passed 31 Play regressions and the professional pixel-grid raster test. These are host tests, not a new desktop installer or full desktop window replay.

## Replay

```sh
node docs/testing/r104-live-alignment/pen-reference.mjs target/pen-alignment-r104/pen wide
node docs/testing/r104-live-alignment/pen-reference.mjs target/pen-alignment-r104/pen narrow
export OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server
node docs/testing/r104-live-alignment/replay.mjs target/web-package target/pen-alignment-r104/replay verify
```

Launch isolated Chrome and a scratch copy on a private daemon. Use `baseline` with the pre-R104 package to see the regression. The candidate checks pointer, keyboard, collapsed Inspector, distribution, immediate Width reflow, repeated no-op, one Undo and bound Save followed by a fresh page mount. The untouched candidate root `.op` and active 4310 project are never used for edits.

For a manual check, open a copy of the [example document](fixture.op), select the rectangle and text in Move, then try **Align right** or **Align bottom** in the Inspector. Do not select the spare ellipse unless testing distribution.

The change covers editable plain roots sharing the selection's coordinate space. Rotated nodes, component instances, nested auto-layout and other transformed cases still use earlier entry points. Fonts and typography are not deliberately altered by this change.
