# FX-06 · CPU raster tail attribution

This extends [MP4 attribution](mp4-attribution.md) without changing the
fixture, production paint or strict MP4 checks. The frame-zero traces use
the two actual scene painters. A second experiment replays equal
premultiplied restore inputs with the two shipped raster implementations.
Those controls do not feed either product export.

[R20 same-build controls](raster-build-control.md) test the native raster
precision switch against these replays without adding it to either product.

## The one-pixel reproduction

The source and destination below come from the equal isolated Alpha mask
restore inputs at original board pixel `(327,26)`. To replay only that
composite, no browser UI, effects document, PNG, video or recorder is needed.

```sh
export OP_MP4_ATTRIBUTION_DIR="$PWD/target/r16-single-pixel"
python3 scripts/render-parity/raster-tail-compare.py "$OP_MP4_ATTRIBUTION_DIR" pixel
node scripts/render-parity/raster-tail-restore.mjs
cargo test --locked -p op-render-export --features raster-trace --lib \
  capture_raster_tail_restore_replays -- --ignored --nocapture
xxd -p "$OP_MP4_ATTRIBUTION_DIR/restore-web/single-pixel-none.rgba"
xxd -p "$OP_MP4_ATTRIBUTION_DIR/restore-native/single-pixel-none.rgba"
```

The 1×1 diagnostic uses direct `RGBA8888 Premul` storage, explicit sRGB,
an identity matrix, no clip, an integer-aligned `drawImage`, and full-opacity
SrcOver. It supplies source `[0,0,82,82]` and destination `[15,30,17,83]`
to both runtimes. Observed CanvasKit output was `0a145d8a`
(`[10,20,93,138]`), native Skia `0a145e8a` (`[10,20,94,138]`).
This reproduces a difference without a shader, sampling offset,
antialiasing, matrix cancellation, video encoder or color-space mismatch.
It does not establish which C++ instruction, version change or build choice
inside either pinned binary produced the result.

The same command also writes a separate 1×1 DstIn control. Its mask and
destination come from `(352,137)` in the original Vector run. With no AA
both engines give `[232,5,221,232]`. The full AA restore is needed to
reproduce the difference at that point. Both tiny controls check the
allocated source and destination bytes before drawing.

## Recreate both products and their intermediate frames

Start with the build, stage, daemon export, native trace and unmodified
offline product steps in [MP4 attribution](mp4-attribution.md). Keep their
outputs in `OP_MP4_ATTRIBUTION_DIR`. In particular keep the original
`web-mount.mp4`, `daemon-mount.mp4` and both full readbacks in that root.
Stop the daemon before running the offline browser. Do not refresh the
fixture from another renderer or replace either product output with controls.

```sh
cargo test --locked -p op-render-export --features raster-trace --lib \
  capture_raster_tail_stages -- --ignored --nocapture
python3 scripts/render-parity/raster-tail-stage.py \
  "$OP_MP4_ATTRIBUTION_DIR/site" "$OP_MP4_ATTRIBUTION_DIR/traced-site"
mkdir -p "$OP_MP4_ATTRIBUTION_DIR/traced"
python3 scripts/render-parity/mask-export-proof.py \
  --output "$OP_MP4_ATTRIBUTION_DIR/traced" serve --mp4-attribution --raster-tail \
  --port 18835 --site "$OP_MP4_ATTRIBUTION_DIR/traced-site"
```

In a fresh browser tab at `http://127.0.0.1:18835/`, wait for the same
`html[data-fx=ready]`. Arm the temporary trace and regular export capture.

```js
window.fx06 = await import('/mp4-attribution.js');
await (await import('/raster-tail-probe.js')).arm();
await fx06.prepare();
```

Use the actual editor **File → Export → MP4** with the selected
**Mask Export Board**. Use Mount, 12 fps, 1×, white background, no reduced
motion and automatic 1 s duration. Once the real Web export appears in
`fx.downloads`, call these in the same page.

```js
await fx06.finish();
await fxRasterTail.finish();
```

The traced Web capture must be byte-identical to the unmodified Web export
and readback. The stage tracer records the scene's unchanged first export
paint, before the encoder loop. It verifies this paint matches the actual
frame zero byte for byte. The native observer is an opt-in test feature
and the Web taps exist only in a copy of the wasm-bindgen JS snippets.
The native asset-discovery 1×1 prepaint is not a product frame.

## Compare the stages and replay each suspected restore

```sh
python3 scripts/render-parity/raster-tail-compare.py "$OP_MP4_ATTRIBUTION_DIR" inputs
node scripts/render-parity/raster-tail-restore.mjs
cargo test --locked -p op-render-export --features raster-trace --lib \
  capture_raster_tail_restore_replays -- --ignored --nocapture
python3 scripts/render-parity/raster-tail-compare.py "$OP_MP4_ATTRIBUTION_DIR" report
```

The report aligns texture layer origins, allocation sizes and f32 matrices.
It records before-shader bytes, the actual backdrop snapshots and their
child matrices, the clipped shader result, a diagnostic same-paint
unclipped shader and raw premultiplied child/parent/result bytes for each
restore. It tracks each of the historical 64 differing pixels and its raw
3×3 neighborhood. The first pixel has a separate 5×5 neighborhood. Stage
IDs are normalized only after excluding the native asset-discovery pass.

For the **original** board, all four clipped and unclipped shader draws
are pixel-identical across the two hosts. One backdrop snapshot carries
12 already-existing differences far from that shader's output. Layer
allocation geometry and forward parent CTMs agree. Some child-matrix
coefficients differ at the f32 boundary, and CanvasKit sometimes retains
tiny translations from inverse concat on restore, but the modeled
restores on native produce identical output when given those measured
CanvasKit restore matrices.

At `(327,26)`, the completed Alpha mask run is `[0,0,82,82]` and its
parent is `[15,30,17,83]` in both traces. The actual rounded AA coverage is
also equal in the opaque-white coverage-only replay (`82` at this pixel).
The full AA SrcOver restore replays both actual parents byte for byte and
produces blue **42** on CanvasKit and **41** on native. With AA and clip
removed for diagnosis, the standalone 1×1 case above still differs in
the *opposite* direction. The two board-glass restores first diverge even
with no effective parent AA. The Vector experiment replays each host's
captured inputs separately, then cross-compares only the local restore.
At `(352,137)`, the Vector DstIn replay retains the original rounded AA
clip. The coverage-only result is 242 on both hosts, and the masked
color is native `[233,5,222,233]` versus CanvasKit `[233,6,222,233]`.
Turning off AA, correcting coordinates, or rounding one final image would
not be a lossless fix for these observed cases.

The strict MP4 test remains a separate and genuine failure. The original
downloads have the same 13 PTS and keyframes, but the unchanged test fails
at frame 0 Y position `(324,22)`, 40 versus 41, with maximum I420 delta
4/255. Replay the equality-of-encoder-input test and the **unaltered**
strict product gate as documented in [MP4 attribution](mp4-attribution.md).
