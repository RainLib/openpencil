# R145 · Web text weight and native ink

The old Web inspector saved Inter 700 correctly but painted the same pixels as
400. The packaged CanvasKit exposes only `PaintStyle.Fill` and `PaintStyle.Stroke`.
The former bold branch checked for the unavailable `StrokeAndFill` and did
nothing. The desktop's native Skia used a 6%-of-font-size outline over the
lightweight face and compensated the measured advance by 3%.

The Web bridge now uses the same outline width and advance only on registered
faces below weight 500 without the bold flag. It looks up `OS/2` metadata at
registration and applies the outline from a reusable paint. Translucent text
composites fill and stroke in a bounded layer, applying the authored alpha once.
Real Medium or heavier faces, unknown faces, emoji fallback, and regular text
do not receive an additional outline. The native renderer and document wire
format remain unchanged.

## Observed editor and Skia result

| Actual 100%, DPR 2 crop, 760 and 1100 CSS px | Web 400 | Web 700 | Native 700 | Relative 700 area delta |
| --- | ---: | ---: | ---: | ---: |
| Before | 11,197.64 | 11,197.64 | 18,172.14 | 38.38% |
| After | 11,197.64 | 18,679.62 | 18,172.14 | 2.79% |

The weighted area sums coverage from the red channel on an opaque board.
The after-build Web 700 and Skia 700 also share the same **exact measured
ink bounds**, `[34, 58, 491, 150]` in the registered 2× crop coordinates. The
Web 400 crop hash is unchanged. This is cross-renderer fidelity for the
tested Inter style, not an assertion of byte-identical antialiasing.

- At both widths, trusted pointer clicks opened the existing **Regular**
  dropdown and selected **Bold** in the Rust Inspector. The only model change
  was the editable text weight. One Undo restored the original regular pixels,
  Redo restored the exact bold crop, File → Save returned 200, and a new
  Chrome profile and daemon cold-opened the actual saved file. The old and
  new builds wrote the same document bytes at both widths. The native Skia
  release rasterized those exact saved bytes without OS pointer input.
- At the CanvasKit bridge, the real packaged binary shows heavier ink on the
  registered Inter face, one alpha application at 50%, no regular-paint state
  leakage, and no second outline after substituting the actual DM Mono Medium
  face. Removing the imported face restores the bundled fallback.
- The R142 real Goodies action replay passed again at both widths, including
  live shader pixels, Undo/Redo, narrow inspector edits, and cold open. The
  combined R143/R145 Web package passed the 6,291,456-byte gzip and zero
  `env.*` import gates at 6,217,392 bytes. Separate SVG colour acceptance is
  tracked with R143.
- The published R146 geometry preview kept the exact same measured Web
  400 and 700 area and undo/save/reopen behavior at both widths. Its native
  Skia rerender stays 2.79% apart in 700 weighted ink. [Final release retest](geometry-release.json)

[Old Web, Bold selected](web-before.png) · [New Web, Bold selected](web-after.png) ·
[Native Skia artwork](native-bold.png) · [Before receipt](before.json) · [After receipt](after.json)

```sh
node --test crates/op-host-web/tests/op_ck_bridge_contract.test.mjs
node docs/testing/r145-web-font-weight/replay.mjs "$NEW_OUT" "$PACKAGE" "$WEB_SERVER" "$DESKTOP"
```

This covers missing synthetic bold on a single registered face. Per-axis
variable font instancing, complex-script shaping, the complete Pen font
picker and native OS interactions are separate parity items.
