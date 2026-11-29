# R202 · Shader card anchoring and numeric input witness

Fresh signed-out Pen, a synthetic rectangle, dark theme and DPR 2. The raw
shader was requested only from the verified public example asset. No
account, assistant, or provider responses were delivered. The official
[Pen Shader guide](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies)
describes the example and its Rows input. Positions and physical hits here
come from the actual editor replay.

| CSS viewport | Both editors, empty `[x, y, w, h]` | Both editors, loaded `[x, y, w, h]` |
| --- | --- | --- |
| 1298 × 900 | `[801, 471.5, 264, 418.75]` | `[801, 148, 264, 742]` |
| 820 × 760 | `[323, 331.5, 264, 418.75]` | `[323, 10, 264, 742]` |

In the compact viewport the loaded card is still 742 px high. A point
at `[455, 727]` hits the Shader above the live composer underneath.
The upper card is also the first hit in the top-bar band. Keeping every
Shader field above the composer used to raise the empty card by
51.25 px and cut the compact loaded card to 639 px. Other popup kinds
retain their existing placement rules.

## OpenPencil verification

The final Web release matched all four bounds above exactly. At 820 × 760
a trusted click at `[455,35]` opened the Shader type menu rather than
the covered top bar. At `[455,727]` the last field accepted typed `0.5`
as `u_sourceColour`, instead of typing into the composer. One Undo
restored the authored shader with the unrelated effect and layer intact.
The full source authoring replay ran at both widths, returned Save 200,
and reopened the compact card at the same bound without a shader-source
request. The saved document also produced `[0,74,37]` in desktop Skia.
This is not a test of native-window pointer routing.

The unchanged 6 MiB gate passed at 6,287,095 optimized gzip bytes with
zero `env.*` imports. Shared Inspector tests, Web Shader round-trip and
native Skia Shader tests passed. The independent preview serves the exact
tested bundle and leaves 4334 untouched.
[Local preview](http://127.0.0.1:4335/?locale=zh-CN) · [OpenPencil receipt](openpencil-receipt.json).

## What Pen's numeric bar actually did

The held-move observation below was superseded by the
[R203 captured pointer replay](../r203-shader-range/README.md). With
`button: 'left'` throughout, Pen updates the value during the hold.
The original move omitted the button and caused Chrome to lose capture.

For the same Rows range of 16–140, the 238 px bar displayed 45, 78 and
111 after pressing at 25%, 50% and 75%. A held press at 25% displayed
45 before any move. Moving to 65% and 75%, then releasing, still
displayed 45 at both widths. A new click at 75% displayed 111.
Double-clicking the number focused the real Rows text input at 111.
The Gain midpoint displayed 2.00 and Source colour displayed 0.50.
These are visible values, not a claim about the persisted floating-point
precision. We did not observe continuous scrubbing in these runs.

[Pen compact card](pen-compact-loaded.png) · [OpenPencil compact card](openpencil-compact-loaded.png) ·
[Upper type menu](openpencil-compact-type.png) · [Edited last field](openpencil-compact-last-field.png) ·
[Pen geometry and trusted input receipt](pen-reference.json).

```sh
ref=docs/testing/r196-pen-shader-card
node "$ref/replay.mjs" "$PWD" target/pen-alignment-workspace/r202-pen-wide \
  wide reviewed-static "$ref/verified-assets.json" geometry-input
node "$ref/replay.mjs" "$PWD" target/pen-alignment-workspace/r202-pen-compact \
  compact reviewed-static "$ref/verified-assets.json" geometry-input
node docs/testing/r199-shader-authoring/replay.mjs \
  target/pen-alignment-workspace/r202-openpencil target/web-package-build \
  target/debug/op-host-web-server --parameters target/debug/openpencil-desktop --anchors
```
