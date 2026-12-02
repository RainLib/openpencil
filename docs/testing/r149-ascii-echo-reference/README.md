# R149 · Pen ASCII Echo parameter pane

**Rows is a scrub control with a real text editor, not a native range
input.** Text entry commits on Enter or Tab. Escape cancels the active
draft first, then closes the pane on a second press. The values and
paint changed on both viewports while the original Frame, Fill, shadow,
Text and vector survived the typed edits and Undo. This follows the
documented route through the shader name above the selected layer.
[Pen's shader editing guidance](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies)

Fresh signed-out Pen in Chrome 158, dark theme, 100% canvas zoom, and
DPR 2 at **1298 × 1029** and **760 × 760** CSS px. The replay rebuilds
the [R144 synthetic scene](../r144-goodies-effect-reference/README.md)
through visible UI, adds the same effect, and opens the same canvas
badge. It does not read Pen code or rely on an OpenPencil release.
Raw Copy packets are from the visible Layers context action, intercepted
in the disposable tab only. [Full pane at both widths](pane.png)

## Geometry and focus

Rects below are `[x, y, width, height]` in viewport CSS px. The
narrow pane scrolls 759 px of content inside a 700 px viewport.

| Control | Wide | Narrow |
| --- | --- | --- |
| Inspector scroll surface | `[1069, 52, 221, 759]` | `[531, 52, 221, 700]` |
| Rows scrub surface | `[1085, 412, 191, 24]` | `[547, 412, 191, 24]` |
| Right-aligned Rows field, displaying `68` | `[1247.047, 412, 20.953, 24]` | `[709.047, 412, 20.953, 24]` |
| Speed scrub surface | `[1085, 604, 191, 24]` | `[547, 604, 191, 24]` |
| Image / Background / Object | `y=253`, widths `49.047 / 79.156 / 50.797`, height `22` | Same widths and y, translated left by `538` px |

Opening from the badge did not automatically focus Rows. At rest a
191 × 24 px div owns the pointer and the right-hand `input[type=text]`
is not pointer-hittable. Clicking the visible number activates that
input and selects its entire text. The input is then hit-testable and
keyboard editable. The next numeric row starts 32 px down. **Enter**
committed to Rows and returned DOM focus to the body with the pane
open. **Tab** committed and selected all of the Key field. [Focus states](focus.png)

## Rows · commit, cancel, and history

| Trusted input | Actual display and Copy result |
| --- | --- |
| Enter `24` | Shows 24 and writes numeric `u_rows: 24`. |
| Tab from `112` | Shows 112, writes numeric 112 and advances to Key. |
| Escape while `39` is an active draft | Reverts display to 112 and blurs the field without closing the pane or changing Copy. Escape again returns to ordinary layer properties with the Frame selected. |
| Undo twice, outside the field draft | First restores 24. Second restores the full starting packet, including Rows **68.08**, original effect and shadow, the Frame's solid Fill, and both children. |
| Enter an untouched value, wide | Display remains `68` and Copy stays **68.08**. |
| Enter `42.75`, wide | Display rounds to `43`, Copy preserves **42.75**. |
| Enter `-17` / `1000`, wide | Clamps to **16 / 140** in both display and Copy. |
| Enter `oops`, wide | Clears the attempted text back to 68. Copy stays 68.08. |

A separate wide **54 CSS px** horizontal scrub changed the row to
`35` while held and left it there on release. Copy contained **34.6**
and paint had changed before release. In this sequence Cmd+Z removed the
shader itself, leaving the pre-existing shadow. It did **not** undo
only the scrub. A following Cmd+Shift+Z did not restore the shader in
the sampled run. Do not infer global drag or Redo behavior, or copy
this history difference into the local design.

The registered inside crop is **288,684** device pixels. Across the
nine pairs of default and Rows 24 screenshots, **13,769–15,924**
pixels changed. Rows 24 versus Rows 112 changed **12,767–14,767**.
These counts include animation, so they are not an isolated estimate
of the edit. The dominant paper color gives a second spatial check.
Median non-paper cluster area in the three captures at each size was
**9** device pixels at Rows 24 and **4** at Rows 112. The uncommitted
24 text draft stayed in the default cluster range of **6–8**. The
uncommitted 39 draft stayed at the prior Rows 112 cluster size of **4**.
These are measured raster clusters, not logical shader cells.
[Default, Rows 24 and Rows 112](rows.png)

## Sampler, clock, and other fields

- **Background** starts active without an explicit sampler override.
  With Speed 0, clicking **Object** writes `u_backdrop: "pencil:object"`
  and changes at least **73,290** inside pixels in every default/Object
  frame pair. Returning to Background removes the key and returns
  within **957** changed pixels of the original Speed 0 Background
  samples. The outside region stayed exact. Undo each click restored
  the prior binding while keeping the parent effect and children.
  [Background, Object, returned Background](source.png)
- **Image**, wide, opens a **No image** preview, path field and upload
  control. That selection writes an explicit empty string. A trusted
  file picker loaded a generated 32 × 32 four-colour image, changed
  **216,867** inside pixels and wrote a local project image reference.
  One Undo restored the empty Image binding. No outside pixel changed.
  [Empty, bound, and undone Image](image.png)
- **Speed**, both widths, commits `u_speed: 0`. With Background,
  roughly 0.3 seconds between captured frames changed **742–918**
  inside pixels at Speed 0 versus **5,150–5,496** at the default display
  of `1.00`. The wide `2.00` trial changed **7,705–7,780**. Speed 0
  is **not** a freeze. There was no direct time/phase field in the
  mounted pane. These counts do not determine the timing equation.

Other wide commits wrote the following real scalar or colour overrides.
The non-edited fields, parent stack and both child records were held,
and a single Undo restored each prior packet. The receipt also records
the sampled frame deltas. Motion was still active, so a difference
alone does not identify the transfer function of each knob.

| Visible input | Tested stored override |
| --- | --- |
| Key / Gain | `u_key: 0.25` / `u_gain: 2.1` |
| Shimmer / Stars / Echo | `u_shimmer: 0` / `u_stars: 0` / `u_echo: 0` |
| Use paper colour / Source colour | `u_paperOpacity: 0` / `u_sourceColour: 0.25` |
| Ink / Paper | `u_ink: "#ff7a28"` / `u_paper: "#432189"` through the actual hex fields |

Texture modes agree with the public distinction between a document
image, the rendered object and the backdrop. A sampled visual change
does not reveal the internal shader or prove exact behaviour on
different content, clipping, zoom or transforms. Exact Pen Copy Fill
payloads, alpha input editing and a cross-platform clock were not
measured. [Drawing and editing](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies)

## Reproduce

```sh
r149=$(mktemp -d)
base=docs/testing/r149-ascii-echo-reference
node "$base/pen.mjs" "$r149/guest" both
node "$base/image.mjs" "$r149/local-image"
node "$base/summarize.mjs" "$r149/guest/wide" "$r149/guest/narrow" "$r149/verified" "$r149/local-image/image"
```

Verified with disposable profiles and the R144 request-stage gate.
Only the known public boot, Inter, poster and shader GETs were allowed.
There were zero provider or application-service responses. The shader
was requested by the real UI and its body was never collected. Raw
temporary captures were `/tmp/op-r149-final.jfm1hB` and
`/tmp/op-r149-image.IpNCAH`. The crops are unscaled and the compact
receipt redacts scratch project UUIDs while preserving raw Copy
digests. No native or Wasm build or local release was run.
[Compact receipt](reference.json) · [OpenPencil acceptance and source seams](acceptance.md)
