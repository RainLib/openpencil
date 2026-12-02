# FX-06 · Isolated whole-clip native CPU shadow (R51)

The two R47 object replacements are enough to make the **unchanged R16
fixture** byte-identical to a fresh, independent Web File export on the
measured arm64 host. Only a throwaway native **test executable** uses the
replacement objects. The ordinary native output still fails the original
strict test. There is no production dispatch switch or new export mode.

## Replay the matched-input restores

Use the [R46 inputs and traces](mp4-independent-recheck.md) and the
[R47 toolchain, archives, and probes](skia-restore-control.md). Use the
verified m148 sources/headers and archive from that experiment, not a
different version or a rebuild of the entire vendor library. R46 must
include its `raster-tail.json`, `restore-inputs.json`, and both pinned
restore replay directories. The second Vector pair is deliberately kept
separate from the first.

```sh
r46="$PWD/target/r46-fx06-independent-gate-receipts"
r47="$PWD/target/r47-skia-composite-control-receipts"
r51="$PWD/target/r51-fx06-shadow-receipts"
script="$PWD/scripts/render-parity"
matrix="$r51/restore-matrix"
mkdir -p "$matrix"
python3 "$script/skia-restore-control.py" prepare "$r46" "$matrix" --full-trace
python3 "$script/skia-restore-control.py" run "$matrix" native "$r47/probe-arm64"
python3 "$script/skia-restore-control.py" run "$matrix" wasm node "$r47/probe-wasm.js"
for arm in native-rebuilt native-portable-row native-scalar-pipeline native-both; do
  python3 "$script/skia-restore-control.py" run "$matrix" "$arm" "$r47/native-objects/$arm"
done
python3 "$script/skia-restore-control.py" compare "$r46" "$matrix" --native-controls
python3 "$script/mp4-shadow-analysis.py" restores "$r46" "$r51"
jq -e 'length == 30 and all(.[]; .matchedWasmVsPinnedCanvasKitChangedPixels == 0 and
  .nativeControls["native-both"].changedPixelsVsWasm == 0)' "$matrix/matched-comparison.json"
jq -e '.originalPoints == 64 and .remainingAtFirstRestore == []' "$r51/restore-coverage.json"
```

This replays 14 R47 buffers and adds four modes each (AA, hard, no clip,
and coverage alone) for the two glass/backdrop restores and for both
captured Vector run source/parent pairs. The result includes all 64
original differing points at the stages where each first appears.
Motion glass, the backdrop sample, the Alpha run, the Vector mask, and
the final Vector run account for 12, 16, 14, 1, and 21 of these distinct
points. The native default rebuild remains a same-compiler control.
Neither the comparison nor this replay supplies pixels to an encoder.
The row-only control clears all 12 and 16 changed pixels on the glass
and backdrop restores with the board's rectangular parent clip. The
scalar pipeline clears the rounded-AA Alpha and Vector restores instead
(23, 1 and 49 changed pixels on the Alpha run, each Vector mask pair and
each Vector run pair, respectively). These are whole replay buffer counts,
including downstream differences, not additional unique first points.

## Relink once in a scratch directory

On the measured macOS arm64 host, the recipe below captures the normal
Cargo Rustc command for the diagnostic **test** crate. Wasm, native Skia,
and all package dependencies stay the same. The second link writes only to
`isolated-link/shadow`, without the normal incremental store. It loads
R47's `row-portable.o` and `pipeline-scalar.o` ahead of the normal archive.
Check the linker map for both replacements and that the corresponding
archive objects were not also selected. This does not set a private flag,
change an archive on disk or require a fresh vendor build.

```sh
link="$r51/isolated-link"
mkdir -p "$link"
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
OP_R51_RUSTC_CAPTURE="$link/normal-rustc.json" RUSTC_WRAPPER="$script/mp4-shadow-rustc.py" \
  cargo test --locked --offline -p op-render-export --features raster-trace,op-host-native/gl-host \
  --lib --no-run --message-format=json > "$r51/native-build.jsonl"
jq -er 'select(.reason == "compiler-artifact" and .target.name == "op_render_export"
  and .profile.test) | .executable' "$r51/native-build.jsonl" > "$link/normal-exe.txt"
product_skia=$(jq -er 'select(.reason == "build-script-executed" and
  (.package_id | contains("skia-bindings"))) | .linked_paths[]' "$r51/native-build.jsonl")
row="$r47/native-objects/row-portable.o"
pipeline="$r47/native-objects/pipeline-scalar.o"
shasum -a 256 "$product_skia/libskia.a" "$product_skia/libskia-bindings.a" "$row" "$pipeline" \
  > "$link/inputs-before.sha256"
python3 "$script/mp4-shadow-rustc.py" relink "$link/normal-rustc.json" "$link/shadow" \
  "$row" "$pipeline"
printf '%s/%s\n' "$link/shadow" "$(basename "$(cat "$link/normal-exe.txt")")" \
  > "$link/shadow-exe.txt"
rg 'row-portable\.o|pipeline-scalar\.o|core\.SkOpts\.o|core\.SkBlitRow_opts\.o' \
  "$link/shadow/shadow.map" | awk '/^\[[[:space:]]*[0-9]+\] /' > "$link/selected-objects.log"
cat "$link/selected-objects.log"
shasum -a 256 -c "$link/inputs-before.sha256"
```

If Cargo was already fresh and did not invoke Rustc, touch the test-only
`mp4_shadow_tests.rs` and run the wrapper command again. Do not use an
archive from a different build directory or substitute a desktop/daemon
binary for the ignored test invocation.

## Export the original on both paths

Mount the real Web editor with the current pinned CanvasKit in an isolated
offline test origin. Do not start a daemon for this Web capture.

```sh
web_target="$PWD/target/fx04-wasm"
mkdir -p "$r51/web/product" "$r51/web-site/pkg"
CARGO_TARGET_DIR="$web_target" cargo build --locked --offline --target wasm32-unknown-unknown \
  -p op-host-web --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$r51/web-site/pkg" \
  "$web_target/wasm32-unknown-unknown/debug/op_host_web.wasm"
bash tools/stage-web-assets.sh "$r51/web-site/pkg/assets"
cp -R crates/op-host-web/assets/canvaskit "$r51/web-site/canvaskit"
python3 "$script/mask-export-proof.py" --output "$r51/web" serve \
  --mp4-attribution --port 18851 --site "$r51/web-site"
```

In a fresh browser tab at `http://127.0.0.1:18851/`, use the ordinary
untapped File download and repeat with `fx06.prepare()` (never
`prepare(true)`) as in [R46](mp4-independent-recheck.md#produce-two-independent-files).
Save the ordinary download as
`$r51/web/product/web-mount.mp4`. Preserve the observer's original
`web-mount.mp4`, `web-readback.rgba`, and metadata in `$r51/web`. Both Web
exports must have the same bytes, zero daemon export requests, and the
same 384×240, 13-sample original sequence as the archived Web readbacks
before those archived frame-zero stage buffers are used for comparison.

Use each test executable to call the native File export library
`export_editor_state` with the exact fixture, `effect-board` Mount,
automatic duration, 12 fps, 1×, white and no reduced motion. Neither native
executable reads a Web render or a daemon response. An additional native
paint/read and encode pass records raw frames, then verifies it reproduces
all bytes of its corresponding native export. The stage trace is separate,
only on frame zero, and also checked against that frame's readback.

```sh
native_test=motion::render::mp4_attribution::mp4_shadow::capture_r51_native_shadow
trace_test=motion::render::mp4_attribution::raster_tail::capture_raster_tail_stages
for lane in normal shadow; do
  root="$r51/$lane"
  mkdir -p "$root"
  exe=$(cat "$link/$lane-exe.txt")
  OP_R51_EXPORT_DIR="$root" "$exe" "$native_test" --exact --ignored --nocapture --test-threads=1
  OP_MP4_ATTRIBUTION_DIR="$root" "$exe" "$trace_test" --exact --ignored --nocapture --test-threads=1
  cp "$r51/web/web-readback.rgba" "$root/web-readback.rgba"
  export OP_MP4_ATTRIBUTION_DIR="$root" OP_BROWSER_MP4="$r51/web/product/web-mount.mp4"
  export OP_DAEMON_MP4="$root/native.mp4"
  cargo test --locked --offline -p op-render-export --test motion_playback_parity \
    capture_r46_decoded_i420 -- --ignored --nocapture > "$root/decode.log" 2>&1
  cargo test --locked --offline -p op-motion-export --lib \
    capture_r46_i420_encoder_inputs -- --ignored --nocapture > "$root/input-i420.log" 2>&1
  if cargo test --locked --offline -p op-render-export --test motion_playback_parity \
    browser_and_daemon_mp4_are_frame_and_timestamp_identical -- --ignored --nocapture \
    > "$root/strict.log" 2>&1; then
    printf '0\n' > "$root/strict.exit"
  else
    printf '%s\n' "$?" > "$root/strict.exit"
  fi
done
```

The historic name `OP_DAEMON_MP4` is only the existing test's filename
argument. For the shadow it points to a native library export, not R23 or
a production daemon. For a quieter local timing replay, shut down the
offline site and run the test executables in normal/shadow/shadow/normal
order with no other probes running. Keep throughput numbers separate from
the per-frame render/encode instrumentation. One warmup plus seven whole
exports are executed in each process. No I/O write is timed.

```sh
for item in normal:A shadow:A shadow:B normal:B; do
  lane="${item%:*}"
  root="$r51/$lane/bench-${item#*:}"
  mkdir -p "$root"
  OP_R51_EXPORT_DIR="$root" "$(cat "$link/$lane-exe.txt")" \
    "$native_test" --exact --ignored --nocapture --test-threads=1
  cmp "$root/native.mp4" "$r51/$lane/native.mp4"
  cmp "$root/native-readback.rgba" "$r51/$lane/native-readback.rgba"
done
python3 "$script/mp4-shadow-analysis.py" clip "$r46" "$r51"
```

## Measured boundary

On m136 CanvasKit versus the m148 macOS arm64 native archive, ordinary
native first differs in the motion-glass restore (frame-zero event 8,
board pixel `(145,210)`, native `[16,34,64,255]` versus Web
`[16,33,64,255]`). The final RGBA scan still first differs at `(327,26)`.
Against the unchanged Web 13-frame clip, the shadow has no differing raw
buffers in the 56 aligned frame-zero events, zero RGBA/converted
I420/decoded I420 differences across all 13 frames, identical PTS and
keyframes, and identical original MP4 bytes. The original test passes for
that experimental file pair and still fails with the normal native file.
This is not a renderer-wide equality claim, nor a result for a production
desktop release, interactive preview, normal PNG or R15 under changed
dispatch.

The two replacements affect all matching calls in the scratch process.
They cannot be used as-is in the product. A next bounded implementation
could isolate a CPU-only helper process for native MP4, with a typed export
plan and the same frozen document and already authorized asset snapshot.
Keep editor/preview/PNG/R15 in the ordinary binary and leave R23 and the
offline Web entry point alone. Prove dispatch scope, failure and local I/O
behavior, then test real endpoints, neighboring fixtures, cold startup,
memory and throughput before considering a change. No per-canvas Skia
switch is established here.
