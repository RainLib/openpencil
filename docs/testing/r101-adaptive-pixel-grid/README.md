# R101 adaptive pixel-grid compositing

R96 owns where and when the overlay appears. Its mask, one-device-pixel coverage, document phase, fade above 400%, 15% cap at 550%, setting and editing-only gate are unchanged. R101 replaces its Difference blend on the native Skia and CanvasKit editor renderers.

## Model

The passed-in mask is an internal shader. Its alpha scales the overlay opacity once. The fixed shared blender classifies straight sRGB using linear Rec. 709 relative luminance, picks white below `0.179129` and black above it, and mixes in encoded sRGB. The sRGB power branch uses one Newton correction because both CanvasKit raster's `toLinearSrgb` and plain `pow` shifted a near-boundary test tint. Starting with a float opacity uniform also avoids the observed one-byte Paint-alpha quantization.

This is based on R98's opaque sRGB receipts, not an assertion about Pen's exact tie or transparent-pixel rule. For OpenPencil, the blender preserves destination alpha and returns a zero-alpha destination unchanged. Native supports tagged sRGB and treats an untagged target as sRGB, but declines other tagged spaces. CanvasKit uses the existing default sRGB WebGL target. Nothing changes the document blend vocabulary.

The default Painter operation returns false without drawing. Both supported adapters prepare the effects before the draw and fall back to the R96 Difference pass if setup is unavailable. Both cache the compiled effects and use a direct draw on the active target without application pixel reads, snapshots or a new isolation pass. Skia may still need an internal GPU destination read or copy.

## Reproduce

```sh
node --test crates/op-host-web/tests/op_ck_bridge_adaptive_contrast.test.mjs
tools/check-file-line-cap.sh
git diff --check
```

The Node test runs the production bridge on the repo's pinned CanvasKit WASM. At DPR 1 and 2, it checks 800% and 1600% swatches including `#757575`, `#767676`, `#CF0DCC`, `#847614`, saturated red and blue, unchanged pixels between lines, and equal arm/crossing tint. Its fractional reference has black pairs `[23,15]`, `[37,1]` and `[14,25]`. It also checks single opacity application, partial/zero alpha, lazy cache reuse and atomic rejection when support or compilation is missing.

A standalone WebGL2 replay of the production bridge and shaders on the same asset matched 67/68 of R98's opaque swatches exactly at every tested zoom/DPR pair. Only `#EB0000` was off by one channel code. Both DPRs matched the fractional and alpha controls. This was not a rebuilt Wasm editor session.

After integrating the Jian pin, run these checks in the fixed build target:

```sh
cargo test -p op-editor-ui pixel_grid
cargo test -p op-host-native native_adaptive_contrast
cargo test -p op-engine-ffi professional_pixel_grid_raster
```

The native test uses real Skia with sRGB raster targets at both DPRs and checks unchanged pixels and a rejected non-sRGB target. The shared regression covers enabled and disabled fallbacks, below-threshold paint, authored background, Home, workspace, Play, and the no-grid viewer/scene constructor. Export and standalone Play do not call the editor overlay. In the integrated Web and native editors, replay the R96 setting/timing and pan checks, inspect the mounted Web bridge imports and check high-DPR panning for GPU cost. The worker did not run Cargo or rebuild a target.
