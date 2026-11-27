# FX-06 MP4 attribution

This is a diagnostic for two separate product paths. It does not redefine
pixel parity or change their rendering or encoding settings. The full
[editable mask/effect document](../../crates/op-render-export/tests/fixtures/pen-dev-mask-export.op)
is unchanged. The browser paints with its shipping CanvasKit raster export
surface and downloads its own file. The daemon paints independently with
native Skia and serves a different file. Keep those two files separate from
the cross-fed encoder controls.

## Capture

Use a scratch directory, the pinned vendor checkout, a matching
`wasm-bindgen` CLI and a WebGL-capable browser. This mounts the offline
browser app locally. No node downloads, FFmpeg, remote API or user files
are needed at runtime.

```sh
export OP_MP4_ATTRIBUTION_DIR="$PWD/target/fx06-attribution"
mkdir -p "$OP_MP4_ATTRIBUTION_DIR/site/pkg"
cp crates/op-render-export/tests/fixtures/pen-dev-mask-export.op \
  "$OP_MP4_ATTRIBUTION_DIR/source.op"
cargo build --locked -p op-host-desktop
cargo build --locked --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$OP_MP4_ATTRIBUTION_DIR/site/pkg" \
  target/wasm32-unknown-unknown/debug/op_host_web.wasm
bash tools/stage-web-assets.sh "$OP_MP4_ATTRIBUTION_DIR/site/pkg/assets"
cp -R crates/op-host-web/assets/canvaskit "$OP_MP4_ATTRIBUTION_DIR/site/canvaskit"
```

Start the daemon with the scratch document and profile in one terminal.

```sh
OPENPENCIL_DEV_PROFILE_DIR="$OP_MP4_ATTRIBUTION_DIR/daemon-profile" \
  OPENPENCIL_DEV_INSTANCE_PORT=18833 \
  target/debug/openpencil-desktop --serve-web 18832 \
  "$OP_MP4_ATTRIBUTION_DIR/source.op" --host 127.0.0.1
```

From a second terminal with the same output directory, collect the real
daemon exports and stop the daemon before starting the browser replay.
The diagnostic Rust test re-renders the exact MP4 samples with the same
native frame renderer and saves both the surface bytes and actual RGBA
readback. It also renders with an explicit sRGB raster allocation for
comparison. The second native test and its Node twin execute only a few
identical Skia primitives driven by a [shared literal matrix and paints](../../crates/op-render-export/tests/fixtures/mp4-clip-probe.json).
These narrower probes are not substitutes for either product export.

```sh
python3 scripts/render-parity/mask-export-proof.py --output "$OP_MP4_ATTRIBUTION_DIR" \
  export --daemon http://127.0.0.1:18832
cargo test --locked -p op-render-export --lib capture_native_mp4_ -- --ignored --nocapture
node scripts/render-parity/mp4-clip-probe.mjs
python3 scripts/render-parity/mask-export-proof.py --output "$OP_MP4_ATTRIBUTION_DIR" \
  serve --mp4-attribution --port 18831 --site "$OP_MP4_ATTRIBUTION_DIR/site"
```

Open `http://127.0.0.1:18831/` and wait for `html[data-fx=ready]`.
The attribution site does not forward any export API. Its only connect
origins are its own loopback origin and in-page data/Blob URLs. In the
console run `window.fx06 = await import('/mp4-attribution.js')` and
`await fx06.prepare()`. Then use the mounted app:

1. Select **Mask Export Board** in Layers. Use **File → Export → MP4**.
   Select Mount, 1.00 s (the fixture's automatic duration), 12 FPS, 1×,
   opaque background and no reduced motion. Click Export.
2. Once `fx.downloads` contains `web-mount.mp4`, call `await fx06.finish()`.
   This records all 13 surface and readback frames, returning the original
   pixels to the product encoder throughout.
3. Run `await fx06.prepare(true)` and repeat the same dialog choices.
   Finish after `web-encoder-on-native.mp4` appears in `fx.downloads`.
   This separate control feeds the saved native RGBA bytes into the
   browser's existing encoder instead of its readback. It still encodes
   in browser WASM and never consumes the daemon's video.
4. Check SVG independently. **Editable vector moving on mount** exports a
   vector path with no bitmap. **Backdrop (board vs isolated selection)**
   emits the unsupported-shader diagnostic instead of silently exporting
   a file without the effect.

## Compare

```sh
cargo test --locked -p op-render-export --test motion_playback_parity \
  mp4_controlled_frame_inputs_isolate_raster_from_encoder -- --ignored --nocapture
OP_BROWSER_MP4="$OP_MP4_ATTRIBUTION_DIR/web-mount.mp4" \
OP_DAEMON_MP4="$OP_MP4_ATTRIBUTION_DIR/daemon-mount.mp4" \
  cargo test --locked -p op-render-export --test motion_playback_parity \
  browser_and_daemon_mp4_are_frame_and_timestamp_identical -- --ignored --nocapture
cargo test --locked -p op-render-export -p op-motion-export
```

The first test writes `mp4-attribution.json` with all sample times, exact
MP4 PTS ticks, durations, composition offsets, keyframes and per-frame
errors. It cross-feeds **both** input sequences: the native encoder replays
the browser's actual input, and both encoders replay the native input.
The native replay must also match the daemon's actual decoded output.
Deadlines or timing agreement cannot hide a video difference. The second
test is the original, stricter product-to-product check and must use the
two original downloads, never the controls. Diagnostic RGB uses BT.601
with nearest I420 chroma, not FFmpeg's RGB conversion.

### Observed result on arm64 macOS

- Each host's 13-frame readback was byte-identical to its own raster
  storage. Both cross-fed inputs led to byte-identical MP4s across
  native/WASM. Timing matched on all product and control streams.
- The first differing pixel in the full raster was frame 0 at
  `(327, 26)`: CanvasKit `[20,42,74,255]`, native `[20,42,73,255]`.
  Its center maps to about `(-0.186, 17.048)` relative to
  `nested-mask-sample`, on the antialiased edge of the rotated, mirrored
  clip containing the blue backdrop shader and Alpha mask. The maximum
  raw difference was one channel value.
- Explicit sRGB on the native surface did not change any frame. The
  identical primitive rounded-clip and 60% source-over composite had no
  differences. These probes rule out those operations alone. They do not
  identify a single rounding instruction in the complete nested shader
  and mask composition.
- The exact product MP4 gate still fails at frame 0, Y plane pixel
  `(324,22)`, CanvasKit `40` and native `41`. Maximum decoded I420
  delta is `4/255`. No colour rounding, renderer substitution, quality
  settings, clocks or vendor artifacts have been changed to make it pass.

The [frame-zero raster tail probe](raster-tail.md) extends this result
with actual texture-stage traces, matched Alpha/Vector restore controls
and a standalone one-pixel SrcOver reproduction. It does not change
either capture or the strict gate above.
