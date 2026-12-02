# R128 · Goodies Shader selection and compact placement

## Fresh browser evidence

Fresh signed-out Pen drafts and local scratch OpenPencil files ran in
disposable Chrome profiles. Goodies clicks used the interior of **Shader
only** away from the hover menu and recorded trusted pointer/click events.
The OpenPencil reference used the pre-R128 R123 package identified by the
wasm hash in the receipt. No existing user documents or shared previews
were used. [R123 reference](goodies-shader-example-r123.md) · [R128 receipt](goodies-shader-selection-r128.json)

| Selection | Pen | OpenPencil change |
| --- | --- | --- |
| Two Rectangles | Both selected rows stayed in place and no root was added. The Inspector showed the shader above the original fill. Interior samples on both shapes changed by 9,828 and 12,300 RGB bytes. One Cmd+Z returned both sampled interiors to their exact original bytes and retained both selections. | Prepends one editable local preset to each original fill stack in one normal history batch. |
| One hidden Rectangle selected from Layers | The layer eye remained off before apply, after apply and after Undo. A shader row appeared above the original in Fill after clicking, while the interior stayed pixel-identical to the blank background. Undo removed the new fill without changing visibility. | Writes only its fill stack. It does not flip visibility or insert a node. |
| Rectangle + Group | The acknowledgment said one layer was changed and one skipped. The Rectangle's paint changed, both sampled children of the Group were unchanged, and both selected rows remained selected. One Undo restored all sample pixels. | Applies only to the Rectangle. A Group on its own still has no fill action. |
| Rectangle + Text | Both interiors changed in Pen, including the text glyphs. | Still blocked. OpenPencil's existing text paint path does not apply a SkSL fill to glyphs. This patch does not create a fill that appears to have worked but cannot render. |
| Locked or invalid selection | No way to create a genuinely locked layer was found in signed-out Pen in R123. | An explicit lock, locked ancestor, unresolved ID or malformed selection still blocks the action. There is no fallback insertion from a blocked selection. The hidden-ancestor guard also remains. |

The R123 OpenPencil package blocked all eight selected-layer replay cases
with the original document and selection unchanged. R128 keeps the
single-shape fill and keyboard route, including the existing hover-only
preview animation and reduced-motion suppression. It uses the regular
atomic editor batch, so a partial failing write cannot create an undo step
or silently leave a subset of the requested shape fills changed.

## Compact placement

At **562 × 720 / DPR 2** the Pen example landed at approximately
**(500, 360) CSS px**, at unchanged 100% zoom. Hiding the left sidebar
then showed its top-left corner at **(244, 216)** with the 512 × 288
selection unchanged. Widening to 1100 and expanding the Inspector
disclosed the authored origin **(-63, -144)** without changing the
example. On insertion with the sidebar open, the Inspector's DOM card was
`display:none` at 562 and remained hidden after a resize to 760.
With the sidebar closed, its header was **221 × 40** at both widths.
This is responsive shell behavior, not an insertion-specific relocation.

| 562 × 720 case | Preselection band excluding the tools | Resulting centre in CSS px | Authored origin |
| --- | --- | --- | --- |
| Pen | Approximately x=438…562 | (500, 360) | (-63, -144) |
| R123 OpenPencil, measured | x=414…562 | (289.76, 360) | (-328.24, 164) |
| R128 OpenPencil, expected from measured shell geometry | x=414…562 | (488, 360) | (-130, 164) |

The R123 full Inspector occupies x=351.68…554 and y=52…712
after selection. That caused the workaround to move the authored frame
**198.24 px** left of OpenPencil's preselection centre. R128 removes that
shift. The remaining **12 px** centre difference reflects the separate
24 px responsive sidebar difference. OpenPencil ends its sidebar at
x=362 in this narrow window and Pen at x≈386. Wide placement stays
(868, 514.5) in both. These are screen-space comparisons. The two
editors' document origins are not interchangeable.

The existing OpenPencil disclosure hides the full Inspector and restores
the preselection working band, but it toggles `property_panel_collapsed`.
Reusing it automatically would replace the user's current explicit
preference. Reusing Layer Search would hide the Inspector by taking over
the editor. Neither is a feature-local solution. The patch leaves
Inspector and sidebar layout unchanged. On a still-unfixed narrow shell,
the Inspector may cover the correctly placed sample. The scratch replay
temporarily collapses it to sample the real shader paint, verifies the
authored coordinates are untouched, then restores the original state.

### Shared shell handoff

Coordinate with the gradient Inspector work for the remaining responsive
behavior. Compute an effective narrow Inspector presentation from the
preselection workspace width and sidebar state, independent of the
explicit `property_panel_collapsed` choice. Use the same presentation
for the rail reserve and `PropertyPanel::for_selection_in`, the
`editor_panel_chrome` header, the disclosure's accessibility state and
focus, and `editor_navigation_host` disclosure handling. Otherwise,
paint, hit regions and the canvas band can disagree. Collapse to the
measured header where space permits and hide it where the sidebar leaves
too little space. Keep the Goodies insertion coordinates and camera
untouched. Once that shared work lands, use
`--expect-responsive-inspector` below to assert the full Inspector did
not auto-open on narrow insertion.

## Verification

The worker ran real Pen probes and the existing OpenPencil package,
without compiling or building the candidate. Raw screenshots are in
`/tmp/op-r128-goodies.31XAVk`, including `pen-multi`, `pen-hidden`,
`pen-group-final`, `pen-narrow-measured`, `local-selection-r123` and
`local-placement-r123`. No Pen art or shader source is vendored.

In the fixed integration target, run the focused Rust suite.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib goodies_tests
```

Against the already-built candidate, run the two isolated Chrome replays.
The selection replay asserts exact whole-document equality outside the
new fill entries, stable selection, a trusted tile click and one Undo.
The example replay asserts projected preselection placement, focus and
live authored pixels, and still exercises the wide and narrow dialogs.

```sh
r128_out=$(mktemp -d)
server=/absolute/path/to/op-host-web-server
bundle=/absolute/path/to/web-package
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/goodies_shader_selection_replay.py \
  --daemon "$server" --bundle "$bundle" --out "$r128_out/selection"
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/goodies_shader_example_replay.py \
  --daemon "$server" --bundle "$bundle" --out "$r128_out/placement"
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/goodies_shader_tiles_replay.py \
  --daemon "$server" --bundle "$bundle" --out "$r128_out/single-reduced" --reduce
```

Pass `--before-r128` to the selection replay and `--r123` to the
placement replay when using the R123 bundle instead.

The current selection replay expects mixed Text support. Use
`--before-text-fills` for R128 through R141. [R142 glyph and inspector acceptance](r142-text-shader/README.md)
