# R125 · Real shell focus, layer menus, and covered zoom

Independent Chrome profiles at 1298 × 1029 and 820 × 760 CSS px,
DPR 2, compared the anonymous editor with the verified R122 and R125 bundles. The
Pen probe permits only public static resources and builds its own Rectangle
through the canvas. OpenPencil opens a disposable copy of the two-page
editor fixture, never the live preview. The optional REA read of the public
Goodies dialog independently completed and shut down its owned Chrome
(`ev_e80ee3a402ad0e62dc46a78cc395887969053148eb7ddabc0e7084fd2239c79d`).
[Pen interface guide](https://docs.pen.dev/core-concepts/pencil-interface)

| Surface | Observed comparison |
| --- | --- |
| Layer menu placement | All 12 ordinary right-clicks placed the settled menu at the actual pointer plus `(2, −5)` CSS px. Escape returned to the real Rectangle tree row in both products. OpenPencil width `176.438` vs Pen `176.453`. Its `426` px menu is one `28` px row shorter than Pen's `454` px menu. |
| Goodies focus | A direct open and Escape return to Goodies at both widths in both products. OpenPencil's next stops are the visible Play and Sidebar controls. Pen instead reaches Chat history, Chat, Layers and Slides, including offscreen stops in the sampled collapsed sidebar. The forward Tab sequences are not equivalent. |
| Narrow bottom controls | `820 × 760` with a selected Rectangle and open Inspector. Both draw the dock at `[20,704,551,44]` and Zoom level at `[505,724,44,24]` in `(x,y,w,h)`. A trusted click at `(510,736)` opens Zoom in neither version, but R122 incorrectly focused its draft there. R125 now matches Pen's passive blank area, including releasing existing draft focus. Clicking actual text at `(220,726)` still focuses both. `1298 × 1029` has no hit overlap. |
| Missing real commands | Pen has Add flex layout and a Settings child containing Show pixel grid, Snap to pixel grid, Snap to objects and Open settings. OpenPencil still has its independent Layer actions child. Neither the original anchoring nor the restored replays fill these feature gaps. |

[Pen narrow layer menu](pen-layer-menu.png) ·
[OpenPencil narrow layer menu](openpencil-layer-menu.png) ·
[Measured receipts](evidence.json)

## Add flex layout reference

Both wide and narrow Pen samples invoked the real menu command on a selected
74 × 47 Rectangle. The command made a new selected `Frame 1`, offset by
`(−10, −10)`, with an Inspector box of 94 × 67. The Copy action put the new
Frame into a private in-page clipboard sink. The result has `layout: vertical`,
`gap: 10`, `padding: 10`, no fixed width/height, no fill, no clip flag, and a
single existing child with its original dimensions and solid fill. No authored
X/Y remain on the reparented child. A single Undo removed the wrapper and
restored the Rectangle. See [Pen's actual wrapper](pen-flex-frame.png).

This differs from adding flex to an existing nonempty frame. The R61 sample
kept the frame's identity and origin, inferred vertical flow and gap `33`,
set padding `[31,177,48,18]`, and kept its fill while changing fixed size to
content size and removing child positions.
[Existing-frame before, after, and Undo](../../pen-dev-audit/r61-layers-parent-menu/README.md#real-pen-actions-and-limits)

[Synthetic OpenPencil input with both source geometries](flex-source.op)

## Restored integration gates

- The R8 browser replay now checks the measured pointer offset and uses
  `End → Right → Enter` to invoke the real nested Rename command. Both widths
  passed focus restoration, reduced motion, real rename and Ellipse Undo, and
  the file chooser for editable SVG followed by one Undo.
- The R1 replay now goes through the real Play stop, tests ownership of the
  covered percentage button, clicks the real Pages footer, and selects the
  actual white slide before starting its two-slide comparison. Both widths
  passed. The narrow lane also used a real picker, saw the green editable SVG
  paint, saved to the disposable `.op`, then reopened it through File.
- The floating Composer now routes its real text rectangle to editing and
  its empty surface to the existing blank-press path on both hosts. The card
  still blocks the hidden zoom target. R94 repeated multiline text, the
  exposed zoom button and Run Settings without changing the document. All
  58 focused Rust checks passed. The release bundle is 6,274,697 gzip bytes
  with zero `env.*` imports. Builds reuse one Cargo `target`, and the 4315
  R122 package remains unchanged. These replays do not assert that the
  overall Pen and OpenPencil keyboard orders are identical.

```sh
export OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server
R125=docs/testing/r125-shell-focus
OUT=target/pen-alignment-r125
node "$R125/probe.mjs" pen "$OUT/pen"
OPENPENCIL_R125_PASSIVE_DOCK=1 node "$R125/probe.mjs" openpencil "$OUT/openpencil" target/web-package-build
node tools/replay-editor-menus.mjs "$OUT/menus" target/web-package-build "$OPENPENCIL_REPLAY_DAEMON"
node docs/testing/r94-bottom-dock/replay.mjs target/web-package-build "$OUT/draft-regression"
```
