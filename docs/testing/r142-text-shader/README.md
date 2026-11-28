# R142 · Paint editable text with Shader fills

R128's dark Pen guest run applied a Goodies shader to both a Rectangle
and a Text layer. It changed the underlying text glyph pixels and
kept the same mixed selection. Previously OpenPencil rejected the
whole selection. The pinned pre-R142 package reproduces that guard in
the new fixture. [R128 Pen record](../goodies-shader-selection-r128.md)

The shared text painter now puts the existing fill stack behind real
glyph coverage. It reuses the original shaping, wrapping, alignment,
and decorations rather than tinting the text box. The mask is applied
once to an isolated fill stack. Under- and over-lying ordinary fills
remain editable, layer opacity is applied once, and explicit rich-text
run colors still override the inherited node fill. The text edit chrome
is painted outside the mask. The Goodies action now accepts Text alone
or with other paintable types in the existing undo batch.

## Measured on the paired release

| Probe | Actual result |
| --- | --- |
| Chrome 1100 × 760 and 760 × 760, DPR 2 | Trusted mixed select → Goodies → Shaders → Iridescent Glass. No node, geometry, content, fill order beneath the shader, or unrelated sibling changed. Both layers kept selection immediately after apply. |
| Registered live artwork | At least 2,650 opaque glyph pixels changed during apply, with 0 changes at 68,270 previously blank sites per viewport. The selected rectangle also changed. Between two subsequent real screenshots, 798 wide and 2,489 narrow opaque ink points changed. This is actual shader motion on glyphs, not a surrounding highlight or a flat fallback color. |
| Text inspector | The same Text layer showed the shader preset and its two fields. At 760 px a real input changed the sphere radius from 0.4 to 0.25. The serialized result was `[0.5,0.5,0.25,1]` on that text fill only. A separate Undo restored the prior shader; the original mixed append remains one Undo/Redo step. |
| Storage | Each bound Save returned 200. The two saved documents were byte-identical. Cold booting a separate daemon and Chrome on each saved document preserved both stacks and rendered glyph-only color again. |
| Skia | The release desktop binary rendered those exact saved bytes. Compared with its own before raster, 4,754 opaque glyph pixels changed and none of its 60,882 blank sites changed. This is not native OS input or Web/Skia pixel equality. The text faces or metrics merit a separate cross-host comparison. |

The **1298 × 1029** regression also passed the historical mixed-text
Goodies fixture on the new package. The interaction now matches that
Pen trial's applied targets and one-step undo. The local shader here is
Iridescent Glass, not Pen's ASCII Echo. This does not claim catalog,
shader artwork, menu layout, other text faces, or transformed text parity.
Custom texture programs that look up previous fill pixels have not been
compared against Pen's glyph coverage. The SVG export limitation and
whole-layer Shader Effect action remain separate work.

14 Goodies and 18 text-painter Rust tests passed. The package is
**6,216,958 gzip bytes**, with 0 `env.*` imports and unchanged locale and
widget boundaries. A dedicated sample is mounted in the
[local Chrome preview](http://127.0.0.1:4320/). The prior gradient
preview and sample at port 4319 are unchanged.

[Actual narrow artwork](applied-narrow.png) · [Text inspector](inspector-narrow.png) ·
[Browser and native receipts](receipts.json)

## Replay against the release pair

```sh
node docs/testing/r142-text-shader/replay.mjs "$WIDE_OUT" "$PACKAGE" "$WEB_SERVER" wide
node docs/testing/r142-text-shader/replay.mjs "$NARROW_OUT" "$PACKAGE" "$WEB_SERVER" narrow
node docs/testing/r142-text-shader/native.mjs "$DESKTOP" "$WIDE_OUT/wide" "$NARROW_OUT/narrow" "$SKIA_OUT"
```

Use fresh scratch destination paths. For the exact pre-R142 package
recorded in the receipt, pass `wide control` after the server. The
tests use a disposable profile and only same-origin scratch routes.
