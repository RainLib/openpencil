# R144 · Goodies Apply Shader Effect in Pen

**Apply Shader Effect is the third action inside the hovered preview.**
On a selected Frame it filters the composited layer, including its Text
and vector children, while authoring only one parent Effects entry.
**Add Shader Fill** from the same stack instead changes the Frame's fill
behind those children. Both are real, reversible commands. The signed-out
Pen editor exposed them at both tested widths. This agrees with Pen's
public distinction between adding a fill and applying a whole-layer
effect. [Drawing and editing](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies)

## The actual preview

Chrome 158.0.8127.37, dark, DPR 2, canvas zoom 100%, on Nov 29 CST
(Nov 28 UTC in the receipt). Start from a new signed-out `untitled.pen`.
Draw a 318 × 275 solid Frame, with 42 px Inter text `ECHO 144`, an
opaque gray Rectangle and a single pre-existing outer Drop Shadow on
the Frame. Select the Frame, use the header Goodies button and choose
Shaders. The target is **ASCII Echo → Shader only**, not the
neighboring real-use example. The preview contained a loaded 512 px
wide static image. The entire preview is the hover/focus owner, with no
separate overflow button observed.

All rectangles are `[x, y, width, height]` in viewport CSS px after
the gallery settled.

| | 1298 × 1029 | 760 × 760 |
| --- | --- | --- |
| Header Goodies button | `[1186, 12, 28, 28]` | `[648, 12, 28, 28]` |
| Goodies dialog | `[16, 66, 1266, 897]` | `[16, 66, 728, 628]` |
| Shader only preview | `[59.656, 594.75, 277.5, 156.094]` | `[385, 202.422, 154.203, 86.734]` |
| Action stack | `[63.656, 652.844, 269.5, 94]` | `[389, 207.156, 146.203, 78]` |
| First row | `[67.656, 656.844, 261.5, 20]` | `[393, 211.156, 138.203, 16]` |
| Apply Shader Effect row | `[67.656, 700.844, 261.5, 20]` | `[393, 247.156, 138.203, 16]` |

From top to bottom the stack contains **Use Shader Example**, **Add
Shader Fill**, **Apply Shader Effect**, **Copy Fill**. The stack sits
4 px from the preview sides and bottom, has a 6 px radius and 80%
black backdrop, and uses 4 px padding and 2 px gaps. All four are
buttons, not items in a separate menu dialog. In idle and on pointer
leave the stack reaches opacity 0 and is not pointer-hittable. Hovering
the preview reveals it. The hovered row gains a translucent highlight.
With the pointer outside, actual Tab advances through the preview
button and its action buttons. The keyboard-focused effect row is
visibly highlighted. One Escape closes Goodies, returns focus to the
page body and leaves the original Frame selected with unchanged Copy.
[Loaded preview, hover and keyboard crops](menus.png)

## What the clicks actually own

| Trusted action | Actual serialized Copy delta | Visible result |
| --- | --- | --- |
| **Apply Shader Effect** on the Frame, both widths | `effect` expands from `shadow` to `[shadow, shader]`. The Frame Fill stays `#e6dfd5` and both child records are unchanged, including their original fills and editability. | Goodies closes and acknowledges one layer. The same Frame remains selected. The shader row is under Effects **above** Drop Shadow in the wide Inspector, despite serialized order. The narrow unscrolled Inspector clips the second row. |
| **Add Shader Fill** on the same Frame, wide control | `fill` expands from the solid to `[solid, shader]`. The effect is still the original shadow. | Same success toast, but the new shader is at the top of **Fill**, with the solid beneath it. The glyph and vector cores still show their original colors over the new background. This is the explicit row, not R128's direct preview click. |
| **Apply Shader Effect** with only the Text selected, wide | Only that child's own `effect` becomes `shader`. Its original black Fill, content and typography remain. | The Text shows the effect under Effects. It paints a green band across its rendered bounds, including previously blank sites within the text box. The sibling vector and distant Frame ground stay unchanged. This is **not** a glyph-masked Fill. |

The effect and fill records point to the scratch project's
`shaders/ascii-echo.glsl` with the same three explicit input values.
The fill record also carries `enabled: true`. UUIDs are redacted in the
committed Copy excerpt, with original record digests preserved. This is
the user's rich Copy path, not a private application state read. Pen
documents the shader effect as a rendered-node post-process in the
`.pen` schema. [The .pen format](https://docs.pen.dev/for-developers/the-pen-format#typescript-schema)

The Frame trial also selected each child directly after applying
the effect, on both viewports. Each retained its Layers row, ID, original
Fill and no effect of its own. Reselect the Frame and one Cmd+Z restores
the exact prior Copy, three Layers rows and all registered paint samples.
The independent wide fill and Text trials also each revert in one Undo.
[Inspector comparison](inspector.png)

### Selected-layer canvas label

After applying, Pen paints a blue `ascii-echo.glsl` label above the
selected Frame's upper right, aligned to its right edge. Its registered
paint box is 91 × 19 CSS px, about 6 px above the top edge in this
witness. The same label is visible for the Fill control, so it is not
proof of effect ownership by itself. A trusted click on that label
opens the existing shader input pane in the Inspector, with the same
layer name still visible above it. Both widths showed file use,
`u_backdrop` with Background selected, and Rows displaying 68. One
Escape returns to ordinary layer properties with the same effect data
and selection. No uniform was edited. The existing blue mark to the
right of the Frame was also present before apply. [Open and dismissed](badge.png)

## Paint samples

Each cell is changed DPR-2 device pixels out of baseline-mask pixels,
with RGB maximum channel delta greater than 2. Sample coordinates in
the receipt avoid the selection outline and canvas labels. The glyph
sample is drawn from actual rendered black ink, not guessed from the
text box.

| Witness | Black glyph core | Solid gray child | Away from text, cream Frame |
| --- | ---: | ---: | ---: |
| Frame Effect, wide and narrow | 6,429 / 6,429 | 15,232 / 15,232 | 4,352 / 4,352 |
| Frame Fill control, wide | 0 / 6,429 | 0 / 15,232 | 4,352 / 4,352 |
| Text-only Effect, wide | 6,329 / 6,329 | 0 / 15,232 | 0 / 4,352 |

On the Text-only trial 15,969 of 23,949 baseline cream pixels inside
the Text bounds also change. The extra settled sample proves real
motion inside the parent (5,313 wide and 5,324 narrow changed pixels
between post-apply screenshots). In all trials the outside control is
unchanged and one Undo restores all five sample masks byte-for-byte.
This does not assert a particular alpha/sampling rule, render order
from one shadow, other presets, multi-select, or native or exact shader
parity. [Frame before, applied and undone](frame.png) · [Fill and Text controls](controls.png)

## Replay

Run from the repo root with Node 22+ and an installed Chrome. The replay
launches a fresh profile per viewport, creates the artwork with real
input and captures only the outgoing Copy inside that disposable tab.
There are no credentials or existing designs. The default-deny browser
gate admits guest boot assets, public Inter, and only the target's
observed public poster and shader GETs. It does not ask Pen's services
or other accounts for anything. There were zero service/provider
responses in either run. It does not start an OpenPencil preview.

```sh
out=$(mktemp -d)
base=docs/testing/r144-goodies-effect-reference
node "$base/pen.mjs" "$out/raw" both
node "$base/summarize.mjs" "$out/raw/wide" "$out/raw/narrow" "$out/verified"
```

The checked-in crops are unscaled and were produced from the final
raw Chrome captures under `/tmp/op-r144-final.ZXNBT7/run`. The replay
and summarizer passed on both measured viewports. No OpenPencil
release, native GUI, Cargo or Wasm build was run for R144. Use the
separate local test target for the implementation. [Compact reference receipt](reference.json) · [OpenPencil acceptance](acceptance.md)
