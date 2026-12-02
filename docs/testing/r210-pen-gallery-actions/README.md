# R210 · Pen Shader gallery action contracts

Actual `app.pen.dev`, dark, fresh signed-out and not synced, in disposable
Chrome at 1298 × 900 and 820 × 760 logical px, DPR 2. The authored cases ran
at 1298 × 900. Each entry mode began in its own fresh profile. We used
**ASCII Echo → Shader only** and an authored 232 × 200 Rectangle with an
original solid fill. Selected cases included a pre-existing Drop Shadow.
The empty-selection case left the Rectangle in the document and deselected
it before opening ordinary Goodies.

## Dispatch and mutation

| Trusted tile click | Ordinary Goodies, no selection | Ordinary Goodies, Rectangle selected | Shader Gallery from selected empty Shader row |
| --- | --- | --- | --- |
| **Use Shader Example** | Insert and select the full artifact as a new root and leave the old Rectangle. | Add the Shader fill on the Rectangle without inserting an example root. | Add the Shader fill on the Rectangle. Leave empty Shader and Drop Shadow intact. |
| **Add Shader Fill** | Insert and select a simple frame with the Shader fill and no example children. | Add a Shader above the solid in the Inspector, leaving the solid below, and keep the Drop Shadow, selected layer and root count. | Same fill change. Leave empty Shader and Drop Shadow intact. |
| **Apply Shader Effect** | Insert and select a simple frame with white fill and a Shader effect and no example children. | Add one Shader effect above the existing Drop Shadow in the Inspector. Leave Fill and selection alone. | Replace the empty Shader in its existing slot and reopen that loaded card. No second Shader, no Fill edit, no Drop Shadow edit. |
| **Copy Fill** | Write a property payload, show “Fill copied to clipboard”, keep gallery open, and leave layer selection and layer contents unchanged. | Same, with the Rectangle still selected. | Same, with the empty Shader still present behind the gallery. |
| **Tile body** | Same as Use Shader Example. | Same as Add Shader Fill. | Same as Add Shader Fill, not Apply Shader Effect. |

All four hover commands were enabled and hittable in the observed states,
including with nothing selected. Do not disable the add/apply actions solely
because selection is empty. The three authoring commands and the body closed
the gallery when successful. With a selected Rectangle, adding a fill or
effect showed “Applied ASCII Echo — Shader only to 1 layer”. The observed
serialized array order was **[original solid, Shader]** for fills and
**[original shadow, Shader]** for effects. Both put the new row first
visually. A single Undo restored the prior synthetic Rectangle model for the
primary selected authoring cases and restored the empty Shader for the targeted
replacement. In both empty-selection fallbacks, the Inspector measured
512 × 288 at (-63, -144), and one Undo left only the original deselected
Rectangle. Neither fallback requested the full example file.

Launching ordinary Goodies **while the empty Shader card was already open**
also replaced that row and returned to the loaded card. The active Shader edit
context controls replacement in this witness, not just the Gallery button
used to reach the catalog. Apply without an active row added a new effect.

## Hover geometry

Measured as `[x, y, width, height]` in logical px. Large is **Real usage
scene** and small is **Shader only**. Integers in the control column are
nominal dimensions. For exact fractions and hit probes see the receipts.

| Viewport and tile | Tile body | Hover controls |
| --- | --- | --- |
| 1298 × 900, large | `[59.656, 214.938, 567.016, 318.938]` | 2×2, 20 px high, 2 px gap. Use/Add top, Apply/Copy below. First starts at `[67.656, 483.875]`. |
| 1298 × 900, small | `[59.656, 594.750, 277.500, 156.094]` | One column in Use/Add/Apply/Copy order. 261.5 × 20 with 2 px gap, starts at `[67.656, 656.844]`. |
| 820 × 760, large | `[46.266, 204.844, 348.688, 196.125]` | One column in the same order. 332.688 × 20 with 2 px gap, starts at `[54.266, 306.969]`. |
| 820 × 760, small | `[415.031, 204.844, 168.344, 94.688]` | One column in the same order. 152.344 × 16 with 2 px gap, starts at `[423.031, 221.531]`. |

Native HTML buttons expose title-cased command names with the variant appended.
They stay in the DOM when idle but were not pointer-hit targets. The overlay
is inset 8 px from the left, right, and bottom. The tile body is a **separate**
button, with accessible name “Use shader example: ASCII Echo — Shader only”
using lower-case “shader example”. Its wide action click was at `[206, 616]`,
well above the overlay. The compact small variant had hittable body at its
top edge and side gutters, even though an upper interior probe hit an overlay
DIV. Compact click results were not rerun, and these measurements do not
determine an exact breakpoint. Motion assets were gated off.

## Example artifact

The shipped R208 catalog separates `glslFile` from `exampleFile` and
`exampleIndex`. The official static Pen JSON for this family is
`/goodies/shader-library/examples/ascii-echo.pen.json` (HTTP 200,
`application/json`, 8,698 bytes). It is an array of five examples.
The measured variant uses index **1**, a **512 × 288** clipped frame, named
`Shader only` inside the artifact. Index 0 is the large real usage scene.
The inserted editable root is renamed **ASCII Echo — Shader only**, selected
at **(-63, -144)** in this workspace and remains **512 × 288**. Below is the
artwork model order. This is not a single poster layer.

1. Rectangle — Sample ground
2. Rectangle — Warm field
3. Rectangle — Cool field
4. Ellipse — Light disc
5. Text — Backdrop type
6. Rectangle — Dark rule
7. Rectangle — Live backdrop shader

The root has a solid `#EDEDEA` backing. The last child fills the frame and
carries the imported editable Shader fill with its variant overrides. The
example uses both the official JSON and the separately fetched GLSL, not
the gallery's WebP poster. The actual GLSL asset matched the R196/R204
original (HTTP 200, 15,049 bytes). The checkout contains neither raw file.

The expanded Layers sidebar showed the seven children in reverse model order
with only the root selected. The Inspector's local **SVG** export of the
selected root downloaded a 512 × 288 SVG with `viewBox="0 0 512 288"`.
It contained an `image` element and no `path` elements. This export is
distinct from the editable Pen artifact. The exported bytes were temporary
and are not in this checkout.

## Clipboard

Copy Fill used one `navigator.clipboard.write` call with one item containing
**only `text/html`** (296 UTF-8 bytes in each measured context). There was no
`text/plain`, SVG MIME or PNG. The HTML was an empty `span` whose
`data-pen-property-clipboard` attribute holds base64-encoded UTF-8 JSON with
the following structure and observed values, with the private scratch
document ID removed.

```json
{
  "fills": {
    "type": "shader",
    "enabled": true,
    "url": "file:///<scratch-doc>/shaders/ascii-echo.glsl",
    "uniforms": {
      "u_rows": 68.08,
      "u_paper": "#004a25ff",
      "u_ink": "#57f7ffff"
    }
  }
}
```

`fills` is an object, not an array. No raw shader source or nodes were in that
property payload. Paste under Layers → Rectangle → right-click → **Paste**
read the exact captured item through the fake clipboard in the same fresh
document and added the Shader above its original solid, keeping its shadow.
One Undo restored the previous model. A trusted CDP keyboard shortcut did
not exercise a paste or read on the isolated clipboard. There was no system
clipboard access and no test of cross-document or cross-application paste.

[Machine receipt](receipt.json) · [Wide large hover](wide-large-hover.png) ·
[Compact small hover](compact-small-hover.png) · [Expanded inserted example](wide-example-selected.png) ·
[Loaded targeted effect](wide-targeted-effect.png).

## Reproduce

From repository root, with Node 22+ and an existing Chrome executable
(`OPENPENCIL_CHROME_BIN` can override detection).

```sh
replay=docs/testing/r210-pen-gallery-actions/replay.mjs
wide="$(mktemp -d /tmp/op-r210-wide.XXXXXX)"
compact="$(mktemp -d /tmp/op-r210-compact.XXXXXX)"
node "$replay" "$wide" wide all
node "$replay" "$compact" compact all
node docs/testing/r210-pen-gallery-actions/verify.mjs \
  "$wide/wide-receipt.json" "$compact/compact-receipt.json"
```

The optional last argument can also be `layout`, `empty`, `selected`, or
`targeted` for a single scenario. Each profile starts with the existing
public Pen boot allowlist. Thereafter the request gate permits only exact,
reviewed official GETs for the ASCII Echo source, its JSON example, and the
two poster images. It verifies hashes in memory and blocks any other traffic,
including APIs, provider/social requests, other fonts/assets, and videos.
There were zero service/provider responses. Font fallback and dark hover
previews are possible under this gate. No boot or request headers, scratch
IDs, raw third-party files, system clipboard content, or browser profile
are retained. This does not establish signed-in behavior, arbitrary asset
support, concurrent edits, replacing an already-loaded row, unsupported selection
types, or native-host paste. No product source or build was touched.
