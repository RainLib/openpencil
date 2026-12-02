# R144 · Apply a whole-layer effect from Goodies

Goodies → Shaders → Textures now includes a **Shader only** preview of
the local **ASCII** effect. It draws a synthetic scene through the same
effect stack as the document. The preview opens its inset actions on
hover or keyboard focus. **Use Shader Example** inserts that editable
scene. **Apply Shader Effect** adds the existing ASCII preset to a single
editable Frame or Text, then closes Goodies without changing the selection.
The original four fill previews still use their original direct actions.
[Measured Pen comparison](../r144-goodies-effect-reference/README.md)

## Matched behavior and known differences

| Surface | Implemented target |
| --- | --- |
| Preview and stack | Shader-only thumbnail is 16:9 and measures 277.5 px wide at 1298 × 1029 or 154.203 px at 760 × 760. The inset stack uses a 6 px radius, 80% black, 4 px outer inset and inner padding, 2 px row gaps, and 20/16 px rows. Its two rows give 50/42 px stack heights. Exact gallery position differs because the local catalog differs. |
| Pointer and keyboard | Hover reveals the stack and highlights the actual row. Pointer leave hides it unless the preview owns focus. While hidden, its row hits and semantic actions cannot activate. Tab visits the preview, Example and Effect when supported. Escape closes Goodies without writing. Enter and Space route through the same shared action as a press. |
| Support | The local ASCII preset takes a composed Object texture. It does not have an equivalent supported Fill or Copy Fill, so those rows are absent on this card. Bare preview activation reveals the stack instead of implicitly applying an effect. Mixed, hidden, locked, unsupported, or unresolved layers and unsupported collaboration modes do not receive an effect. |
| Ownership and order | Scope is a single real Frame or Text. The existing effect mutator appends the preset in one normal Undo group. On the Frame the authored render order is `[shadow, shader]`, with the ASCII row shown above the shadow. Edit targets and move arrows retain authored indices. An ASCII-containing stack presents newest first. Other stacks retain their previous order. |
| Canvas label | An untransformed eligible selection with a visible ASCII effect has a blue **ASCII shader** label. Activating it reveals and highlights the actual Effects row. Escape dismisses that focus without deselecting. Opening this control may disclose the folded Inspector. It intentionally omits Pen's filename, success toast and uniform pane. The local preset has a fixed Object input and no editable Echo uniforms. |

The local ASCII pattern is static and is not Pen's animated
`ascii-echo.glsl`. No Pen asset or source is used. These checks compare
composition and edit ownership, not exact output color, glyph pattern,
alpha edges or parity for rotated, clipped or mirrored badge placement.

## Integrated browser and desktop evidence

| Step | Evidence |
| --- | --- |
| Idle → hover → row highlight → leave → Tab → Escape | Actual Chrome at 1298 × 1029 and 760 × 760, DPR 2. The hover menu changes the captured pixels in both widths and closes without writing. |
| Frame Effect → badge → child selection | The trusted click changes only the selected Frame's stack. It affects the paper, all 5,694 solid ink samples, and all 24,192 vector-core samples at each width. The outside region remains exact. The badge reveals the scoped Effects row and the Text child remains independently editable. |
| Undo → Redo → Save → cold File Open | One Undo restores the whole page and its pixels, and one Redo restores the effect. Save returned HTTP 200. A second isolated Chrome loaded an unrelated file, opened the saved `.op` through the real picker, and verified the same effect pixels. File Save As produced byte-identical output. |
| Fill, mixed selection and editable example | Direct Iridescent Glass Fill changes the Frame background but leaves opaque glyph and vector cores exact. Mixed selection cannot receive this Effect, but the old Fill flow still works. Text-only Effect leaves the sibling vector and paper exact. Use Shader Example inserts a 512 × 288 editable Frame with three children and one Undo removes it. |
| Desktop Skia on the same saved bytes | The release `openpencil-desktop` headlessly rendered both saved files. Registration accounts for the authored shadow's asymmetric crop. After compositing native alpha onto the measured Web canvas background, 44,672 paper, vector and exterior pixels exactly match CanvasKit in each lane. The ink region still differs. 36,096 of 40,704 sampled pixels are exact, with a mean maximum-channel delta of 1.663 and a worst delta of 193. This proves rendering, not native OS pointer interaction. |

[Web before](web-before.png) · [Goodies hover](web-goodies-hover.png) ·
[Whole-layer effect](web-effect.png) · [Focused row](web-focused-row.png) ·
[Native transparent raster](native-effect.png) ·
[Web release receipt](release.json) · [Desktop receipt](native.json)

The fixed-target release pair passed 19 Goodies widget tests, five raster
effect tests, 26 native menu tests and the three Node oracle tests. The
CanvasKit package was 6,232,383 bytes gzipped with zero `env.*` imports.
The frozen R142 variant remains an optional negative control for this replay.

## Run against an explicitly supplied release pair

The warm lane loads a managed scratch copy of the existing synthetic
[witness](../r144-goodies-effect-reference/witness.op). Only two tiny
top-level registration markers are added to that copy. The cold lane
starts from an unrelated blank witness and uses the actual picker.
The replay starts both daemons on OS-assigned loopback ports and
launches new Chrome profiles. It reads local selection and documents
but drives writes through actual widgets and File Save.

```sh
base=docs/testing/r144-goodies-effect
out=$(mktemp -d)
node --test "$base/model.test.mjs"
node "$base/replay.mjs" "$out/candidate" "$WEB_PACKAGE" "$WEB_SERVER" both
node "$base/native.mjs" "$out/native" "$DESKTOP" "$out/candidate"
```

The optional `both r142` suffix requires the exact immutable R142 Wasm
and server pair recorded in the R142 receipt. It asserts that the ASCII
action is absent and still verifies the real Frame Fill control.

Fixed-target integration can run the shared Goodies and existing raster
effect regressions without allocating another target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib goodies
bash scripts/cargo-local-verify.sh test --locked -p op-render-export --lib shader_effects
```
