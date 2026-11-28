# R105 · Auto width layout versus drawn text

The measured OpenPencil text box is larger than what the browser actually draws. This is a separate problem from [which box the Move command uses](../r104-live-alignment/README.md).

| Actual 16 px plain text `Text for alignment` | Auto width box | Auto height box at width 68 |
| --- | --- | --- |
| Pen, anonymous with public Inter TTF confirmed | 138 × 22 | 68 × 57 |
| Pen, anonymous offline before its first text (font failure observed) | 138 × 22 | 68 × 66 |
| OpenPencil production R99–R101, default font unspecified | 167 × 21 | 68 × 38 |

The OpenPencil 167 × 21 result is from a real **Fixed size** press on the live Inspector, immediately undone. The dimensions match the selection tag in the same browser frame. The Chromium Canvas2D calls that draw the same string in the unmodified production package use a 16 px stack led by `-apple-system`, not an explicitly authored Inter family. That actual fill has 130.09375 px of advance and 128.90625 px of ink, leaving almost 37 px of extra width in the selection box before font parity is even considered. See [paint and layout receipt](font-advance.json) and [the baseline selection](openpencil-auto-width.png).

The separate Pen lane allowed only public Inter requests after the anonymous editor was ready, then disconnected the disposable profile. It saw the same 874,708-byte TTF SHA-256 as R29. Neither a matching width in both Pen font-load states nor the matching Inter label in OpenPencil proves equal font metrics. The fixture values, input and [Pen font receipt](pen-warm.json) are retained so the two effects can be investigated independently.

The source seam is `op-pen-loader/src/canvas_text_height.rs` and `SceneBuildCache`, which already supply each host's paint advance and line boxes for eligible fixed-width, automatic-height text. Auto width does not enter that route. The next change should reconcile intrinsic width with the actual drawn advance, preserve the authored automatic axes, and independently compare equal font files and multi-line text before claiming Pen typography parity. This audit does not change product code.

```sh
node docs/testing/r105-auto-width-audit/pen-warm.mjs target/pen-alignment-r104/auto-width
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r105-auto-width-audit/paint-advance.mjs target/web-package target/pen-alignment-r104/auto-width
```
