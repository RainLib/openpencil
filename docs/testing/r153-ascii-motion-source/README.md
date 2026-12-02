# R153 · ASCII Motion sources and clock

**Background now samples the real lower scene. Speed 0 no longer
freezes the shader.** The selected-layer pane switches between
Background, Object and already linked project images. The legacy fixed
`ascii` preset remains unchanged. This is an original local effect,
not Pen’s shader or assets.

## What a source switch changes

| Source | Reference colour | Stored `sampleInput` override |
| --- | --- | --- |
| Background | Pixels already rendered below the owner in the current compositing scope | Absent. This is also the default for earlier `ascii_motion` documents without a source override. |
| Object | The owner’s composed paint, including glyphs, children and earlier effects | `{"source":"object"}` |
| Linked project image | The chosen resolved bitmap, via the existing project-image texture route | `{"source":"image","url":"relative/path.png"}` |

Every mode retains a separate Object coverage sampler. The reference
only contributes colour. Transparent reference pixels reveal the
Object colour, not the editor’s grid, theme or selection chrome. The
filter preserves premultiplied coverage and applies layer/group opacity
once. Background does not reach behind an isolated compositing
ancestor. The product uses its existing scene capture semantics.

Background and Object are real 79 × 22 and 51 × 22 CSS px controls.
The compact pane keeps Rows, Key and Speed in their existing positions,
with the selector at y=132 for both R149 viewports. Pen’s selector is
at y=253, with Image in the same row as the other two modes. Here only
already resolved document-relative images appear as selectable rows
below Speed. Switching commits one Undo per changed binding and keeps
the selected layer, Fill and other effects intact. Re-clicking the
active choice is a no-op. Returning to Background removes only its
override. No Image row is shown without a valid linked source. If a
saved Image path is missing, the pane identifies it as unlinked and the
shader stage leaves its input paint intact until the project asset is
resolved or the source is changed.

Pen lets the user pick or upload a new Image directly. OpenPencil’s
existing Fill file picker unconditionally writes a Fill and has no
effect or texture-slot target. Reusing it here would be incorrect. R153
does not add that picker or allow arbitrary URLs. It reuses the real
document image grant, loader binding and stage decode route. A saved
effect references the relative asset, not embedded image data or editor
state. [R149 source and timing measurements](../r149-ascii-echo-reference/README.md)

## Crop and clock

The same compatible ancestor surfaces are used in every mode. When
the test switched between the Background capture path and the old
Object path, **1,406** alpha bytes changed in the rounded, fractional
crop despite an identical coverage sampler. Keeping the compositing
scope stable removed that discrepancy. Only Background snapshots the
already painted lower scene. The shader does not apply an extra
silhouette clip. The actual ancestor clip is applied at compositing,
so mode switches do not clip prior shadows, overflow strokes or
antialias the same layer twice.

The ink has a slow shimmer that always advances and a separate
traveling wave controlled by Speed. Both read the same existing
transient shader clock. Explicit export samples stay deterministic at
every Speed, including zero. Static output uses the existing static
clock. Pen also retained motion at zero, but its rate curves and paint
algorithm were not identified. Backdrop-dependent SVG export remains
subject to the existing product guard. Raster and motion export can
sample the composed scene.

## Build-free evidence

```sh
node --test docs/testing/ascii-motion-pane/paint.test.mjs \
  crates/op-host-web/tests/op_ck_texture_pipeline.test.mjs \
  crates/op-host-web/tests/op_ck_bridge_shader.test.mjs \
  docs/testing/r144-goodies-effect/model.test.mjs
node --check docs/testing/ascii-motion-pane/replay.mjs
bash tools/check-widget-boundary.sh
```

All ten Node checks passed. The new tests compile the production SkSL in the shipped CanvasKit,
using the product texture pipeline on a raster surface. They swap two
real translucent lower colours beneath the exact same opaque vector
pixel. Background changes colour at that device coordinate and Object
does not. A real encoded two-colour PNG decodes and paints via the
Image slot. The crops include a nested, rounded, fractional ancestor
at DPR 2 and independent unchanged lower paint visible through an
Object coverage hole. Mode and clock comparisons preserve every
sampled alpha byte and outside RGB pixel.

For time samples 0.25 s and 1 s, total absolute RGB change was
**502,591** at Speed 0 and **2,438,535** at Speed 1. Changing Speed from
1 to 2 at the same nonzero clock sample also changed the output.
Repeated equal samples were byte-identical. Rows 24/112, Key and
ordered composition were also exercised. These are separate pixel
oracles on the local effect, not comparable to Pen’s live pixel counts
or proof of integrated browser or native rendering.

## Fixed-target integration

Run in the coordinator worktree using the standard existing target
and normal bundle gate. Rust tests were authored and syntax checked,
but neither Cargo nor a product build ran in the child worktree.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core ascii_motion
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader ascii_motion
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui ascii_
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui typed_pane
```

Pass the updated staged package and compatible managed Web daemon to
the prepared Chromium replay. Each warm/cold lane uses a fresh
disposable profile and an unused loopback port.

```sh
trial=$(mktemp -d)
node docs/testing/ascii-motion-pane/replay.mjs "$trial/replay" \
  "$OP_WEB_PACKAGE" "$OP_WEB_SERVER" both
```

The replay uses the R144 synthetic Frame with its shadow, text and
vector at 1298 × 1029 and 760 × 760 CSS px / DPR 2. It adds two lower
stripes and stages a generated 32 × 32 PNG next to its scratch copy.
Trusted input checks Speed 0 motion, both reference switches, the
real linked Image, one-step Undo, and an actual Save HTTP 200. A new
managed profile reopens the saved Image with the same real asset.
The Rows 24/112, Tab to Key, canceled 39 and second Escape, exact
42.75 save, real File picker and cold Save As checks remain. Live
screenshots use registered DPR crops and no setter hook or fake time
freeze. The full Chromium replay is authored, not yet run on the
updated bundle.

## Integrated Web release

The fixed target produced the normal release package at 6,257,707 gzip
bytes and zero `env.*` imports. The actual managed Chrome replay completed
at 1298 and 760 CSS px, using identical WASM bytes in both lanes. At
Speed 0 the independently registered paper, glyph and vector regions
changed 15,727 pixels wide and 15,125 compact across the sampled frames.
All 9,800 sampled exterior pixels were byte-identical in each comparison.
Changing the reference had more effect than the residual clock. The
linked Image stayed linked after restart, and its cold raster was much
closer to warm Image than to Object.

Both user-facing Save actions returned HTTP 200 per lane. The raw-image
reference was stored as a relative path. The independent File picker
saved Rows 42.75 as the exact same document bytes after cold open. No
remaining Pen-specific program, raw-image upload, or native animation
verification is implied. The shared core passed 1,681 Rust tests, along
with the loader, Inspector and production CanvasKit checks.

[Actual two-width receipt](web-release.json) · [Background](narrow-background.png)
· [Object](narrow-object.png) · [Linked image](narrow-image.png).
