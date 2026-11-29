# R226 native Skia Pen SDF materializer

The native helper is in
[`frame_pen_sdf.rs`](../../../crates/op-host-native/src/backend/frame_pen_sdf.rs).
It consumes [R224](../r224-sdf-kernels/README.md) and tests against the
asymmetric 64×48 crop measured in R222. The original evidence is available
with `git show 6017de633:docs/testing/pen-sdf-reference-r222.md`. The
[numeric witness](../r224-sdf-kernels/witness.json) is in the R224 dependency.

## Native handoff

- Reuse one `PenSdfEffects::default()` per render-thread cache. It has six
  fixed slots for trusted SkSL programs and does not store tiles or captures.
- Pass the active `&Canvas`, a validated `FieldTile` and either
  `PenSdfInput::Analytic(Geometry)` for an unclipped fill or
  `PenSdfInput::Coverage(&Image)` for a real geometry mask or pre-effect
  subtree capture. Image edges must map to the entire node-local crop.
  An opaque image format is rejected. Actual all-one coverage in an
  alpha-bearing image is valid. Ganesh requires an image from the same
  context and raster requires a realized raster image.
- `materialize` returns `Result<PenSdfField, PenSdfError>` without changing
  the active canvas. The field owns its `Image` and `FieldTile` and can
  outlive the scratch surfaces. Cache fields only within the renderer
  context lifetime and invalidate on geometry or capture generation changes.
- Use `field.to_shader(Some(&image_to_child))` for a raw, clamped, linear
  child with no mips. The matrix maps field-image coordinates to the
  receiving shader basis. In the node-local Y-down basis this is a scale
  of `crop.size / tile.pixels()` and a translation of `crop.origin`.
  The caller owns the fragment basis and the single GLSL Y conversion.
  `field.image()` also exposes the owned signed data for reuse. Do not send
  it through an ordinary color-managed image shader.

The locked `skia-safe` and `skia-bindings` versions are both 0.97.2.
`Canvas::new_surface` uses the active Skia device for true `RGBAF16`, not
`RGBAF16Norm`. All stores use `Src`, identity coordinates, active color-space
metadata and numeric A=1. `Image::to_raw_shader` skips color transfer and
premultiplication. The alpha passes are seed, descending jump steps, signed
distance, Gaussian X then Y, and Scharr. Coverage uses its full-crop scale
with linear filtering and input mips only when available for downsampling.
Scratch sampled data uses nearest filtering and no mips. No production path
reads pixels back, replaces the input or substitutes a different field format.

## Recorded checks in the child

`node docs/testing/r224-sdf-kernels/check.mjs` passed against the vendored
CanvasKit **raster** implementation. Analytic R222 samples matched exactly
at 1× and 2×. The 1× coverage maxima were `0.03125 / 0.00244140625 /
0.0009765625 / 0` in RGBA, and the sparse 2× comparison maxima were
`0.0001220703125 / 0.000244140625 / 0 / 0`. Supplemental CanvasKit raster
assertions also checked the signed axes at 2×, all blank-mask texels and
the missing-seed sentinel. These are kernel baselines, not native test results.

[`frame_pen_sdf_tests.rs`](../../../crates/op-host-native/src/backend/frame_pen_sdf_tests.rs)
adds real Skia raster tests for both producers at 1× and 2×. The tests read
identical-layout half pixels and check negative distances, gradient signs
and magnitudes, A=1, subpixel AA, an Alpha8 difference clip, coverage
resampling, the max-tile seed representation and standalone raw sampling
into a differently tagged destination. No Cargo command or build target
was used in the child. Run the native tests in the integration target.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --lib frame_pen_sdf
```

## Separate active GL proof for integration

Use `gl-host` and the native `SharedSkiaContext::with_frame` pattern in
[`gpu_smoke.rs`](../../../crates/op-host-native/tests/gpu_smoke.rs). A passing
existing smoke test does not exercise this helper. For the SDF witness:

1. Assert an active Ganesh context on the frame canvas. Allocate the full-crop
   alpha-bearing R222 input with `Canvas::new_surface` in that context, and
   materialize both analytic and alpha fields at 1× and 2×. Assert F16 format,
   exact tile dimensions and texture backing for all returned fields.
2. Bind `to_shader` in a RuntimeEffect on the same active context and sample
   clamped negative R, the bilinear zero crossing and signed G. Use a
   differently tagged destination as well to distinguish raw sampling from
   color conversion. Check R222 points, both derivative axes and A=1 using
   same-layout F16 readback **only in the test**, with the live `DirectContext`.
3. Reject a raster input on the GL canvas. If a second GL context is
   available, also verify foreign-context rejection. Report the platform,
   backend and any unavailable F16 support or skipped renderer explicitly.

The helper reports compilation, binding, capability, allocation and snapshot
errors. Skia can defer driver execution past `draw_paint` and snapshot
creation. Only the active GL pixel witness establishes that those commands
produced the right signed data. Scene integration and GL execution remain
outside this child commit.

## Integrated raster and Ganesh checks

The locked Skia raster image implementation rejects `isValid` with a null
recorder, even for a ready raster snapshot. The native compatibility check
now verifies resident pixels with `peek_pixels()` only after excluding lazy
and texture-backed inputs. This borrows a pixmap descriptor and does not
read the field or decode a texture. The Ganesh branch still validates its
texture-backed input against the active recorder.

All six locked native raster tests passed. The separate offscreen Ganesh
test ran on **Apple M5 Pro** using an accelerated CGL context with no window
or raster fallback. At both 1× and 2× the analytic R222 sample points were
exact. The alpha points were inside the documented 1× and 2× tolerances.
The field, coverage and consumer targets were texture-backed. A separate
consumer using a linear-sRGB tagged output returned signed negative values
and the exact zero crossing from a raw child. A raster-only input to the
active Ganesh canvas was rejected. This still does not route `@sdf` from an
authored editor node or exercise a restored renderer context.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --lib frame_pen_sdf
bash scripts/cargo-local-verify.sh test --locked -p op-host-native \
  --features gl-host --lib r222_analytic_and_coverage_in_offscreen_ganesh_gl \
  -- --ignored --nocapture
```
