# ASCII Motion · typed effect pane

This records the original Object-only slice at `9ae6a9c76`. For the
current three-source pane, live Speed 0, updated CanvasKit checks and
managed Chromium replay, see [R153](../r153-ascii-motion-source/README.md).

OpenPencil now has an original animated **ASCII Motion** effect. Add it
through **Effects → + → ASCII Motion** to an editable layer. The
selected-layer badge or the effect's row label opens its parameters in
the Inspector. The new preset ID is `ascii_motion`. The old fixed
`ascii` preset, its saved overrides, and the R144 Goodies action are
unchanged. This slice does not add a Fill or Copy command.

## Controls and ownership

| Field | Default | Applied range | Local behavior |
| --- | ---: | ---: | --- |
| Rows | 68.08 | 16–140 | Sizes square cells from the layer's logical height. The field shows rounded rows without rewriting the stored Float, including on unchanged Enter/blur. |
| Key | 1 | 0–1 | Changes the density of generated strokes in response to sampled luminance. |
| Speed | 1 | 0–4 | Multiplies the phase rate of the traveling ink wave. Zero freezes it locally. |

The same painted rows and hit rects are used by both shells. Click
selects the number. Enter or blur commits. Tab commits and advances
from Rows to Key to Speed. Escape discards the active draft first, then
returns to layer properties on the next press. Invalid or unchanged
drafts do not write. Each changed field creates one Undo step. Undo
restores the prior authoring and closes the scoped pane. The typed
edit is bound to the same layer and effect index, never a partial
multi-selection, virtual instance, hidden slot or locked subtree.

For the two R149 viewport sizes at DPR 2, layout tests pin the existing
221 CSS px Inspector and the measured 191 × 24 CSS px row width/height
and 32 px pitch. The Rows surface begins at `[1085,166]` wide and
`[547,166]` narrow. The real right-aligned draft uses the shared
compact Inspector's 11 px font and numeric style. It is not the exact
active DOM input width or font from Pen. The compact pane omits the
remote source file browser and unimplemented parameters, so absolute
row positions differ from Pen's Rows y=412 and Speed y=604. No horizontal
scrub or fake drag handle is offered. The **Object** source is a
read-only indicator, not a selector with inert rows.
[R149 Pen measurements](../r149-ascii-echo-reference/README.md)

## Scope and time

The original local SkSL runs in the existing ordered **Replace** effect
stage over the layer's composed paint, including real child paint and
previous stages. It leaves authored Fill, text, children and prior
Effects alone. The dot/stroke stencil derives its colour from the
composed object and preserves premultiplied coverage, including
fractional opacity. It does not use any Pen program or asset. The
existing shader clock provides live seconds, zero at static export, or
the explicit motion-export sample. Clock data is never written by
the controls. At Speed 0 the loader supplies an explicit frozen sample.

Pen's default sampler was Background. Its Object and Image modes
were independently measurable, but this local preset binds Object
only. Pen also retained some animation at Speed 0. Its exact stroke,
tone and timing coefficients, non-Object rendering and secondary
controls are out of scope. The local Key and Speed ranges are choices,
not claims about Pen's complete ranges.

## Verified without rebuilding

```sh
node --test docs/testing/ascii-motion-pane/paint.test.mjs \
  crates/op-host-web/tests/op_ck_texture_pipeline.test.mjs \
  crates/op-host-web/tests/op_ck_bridge_shader.test.mjs \
  docs/testing/r144-goodies-effect/model.test.mjs
node --check docs/testing/ascii-motion-pane/replay.mjs
```

All eight Node tests passed. The two new cases compile the actual new
SkSL with the shipped CanvasKit and exercise the production texture
bridge on an off-screen raster surface. Independently changed clock,
Speed, Rows and Key altered **78,747**, **77,214**, **131,904** and
**207,030** RGB pixels, respectively. No sampled outside pixel or
alpha byte changed. The post-process visibly changes synthetic parent,
vector and glyph-like child strokes. Reversing it with a channel-swap
stage changed 140,464 pixels, while identical explicit clock samples
gave byte-identical output. Speed 0 samples were also byte-identical.
This is real CanvasKit evidence, not an integrated Web release or a
native Skia or OS-input test.

## Fixed-target integration still to run

On the coordinator's existing fixed target, run the focused Rust tests
and the normal web bundle checks without changing any gate or cap.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core ascii_motion
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader ascii_motion
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui typed_pane
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui effects_add_menu
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui shader_clock
```

After building in the integration worktree, pass the updated staged
package and compatible managed daemon explicitly. No Cargo or browser
package build was run in the child worktree.

```sh
trial=$(mktemp -d)
node docs/testing/ascii-motion-pane/replay.mjs "$trial/replay" \
  "$OP_WEB_PACKAGE" "$OP_WEB_SERVER" both
```

The authored Chromium replay boots a managed **scratch copy** of the
R144 synthetic Frame at **1298 × 1029 and 760 × 760 CSS px / DPR 2**.
The program is preauthored on that fixture so the acceptance isolates
the visible selected-layer entry and parameter pane. The Effects + add
row is covered separately by the Rust menu hit and core mutation tests.
The replay uses a new port and profile in each warm or cold case. It
drives the real badge, numeric controls, Rows 24/112, keyboard Tab to
Key, canceled 39, both Escape levels, and one-step parameter Undos.
It takes registered canvas captures away from chrome, uses Speed 0
to isolate parameter changes, then resumes motion and saves Rows
**42.75** while the UI shows **43**. It checks a real bound Save 200
and fresh File Open via the chooser, followed by real Save As canonical
verification and continued motion. The **Chromium replay and all Rust
tests are authored, not run** in this lane. No existing preview, account,
or user design is used.

The widget-boundary check passed. The cross-crate duplication check
requires an initialized `vendor/jian` in the integration worktree.
