# R32 presentation camera replay

[Findings and representative pixels](report.md) · [Per-frame geometry and fitted candidates](evidence/geometry.json) · [Replay check results](evidence/gate.json)

The archived comparison is specific to R32. Subsequent [R87](../r87-presentation-motion/README.md) measurements supersede the mid-zoom page-change expectation. Use `check-evidence.py --page-cut` on a new capture with the R87 policy.

Use release CanvasKit WebGL, Chrome, Node with `fetch` and `WebSocket`, and the repo's offline Rust/Wasm toolchain. `R11_CHROME` can point to an alternate Chrome binary. Every browser run opens and closes its own temporary profile. The Pen replay starts from the public, anonymous blank editor and disables networking before drawing the two frames and editable rectangles from the [R27 design](../r27-presentation/two-slides.op). Do not use an existing file or a signed-in or paid surface if the public editor stops allowing the flow. The narrow run draws at the same CSS coordinates before changing viewport.

```sh
bench="$PWD/docs/testing/r32-presentation-camera"
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r32.XXXXXX")
for size in wide narrow; do
  for motion in motion reduce; do
    node "$bench/pen-reference.mjs" "$proof/pen-$size-$motion" "$size" "$motion"
  done
done
```

Stage the local base (`9951635b1`) and fixed revision (`1e3cc75d3`) with the same CanvasKit assets. The R15 observer records actual `beginFrame/endFrame` on the existing bridge and groups product calls by their browser rAF. It delegates to the original callbacks with the original timestamps. The Pen capture only attaches its observer and CDP readback. Never infer displayed FPS from a bridge count or a headless capture.

```sh
bash "$bench/stage.sh" "$proof/site-before" /path/to/local-base-checkout
bash "$bench/stage.sh" "$proof/site-after"
for lane in before after reduce; do
  mkdir "$proof/bound-$lane"
  cp docs/testing/r27-presentation/two-slides.op "$proof/bound-$lane/deck.op"
done
```

Start each loopback server in its own terminal. The first replay mounts original-only scratch files and makes read-only document requests for verification. Test actual Save afterwards, on the `after` scratch only.

```sh
bash "$bench/serve.sh" "$proof/site-before" "$proof/bound-before/deck.op" 19032
bash "$bench/serve.sh" "$proof/site-after" "$proof/bound-after/deck.op" 19033
bash "$bench/serve.sh" "$proof/site-after" "$proof/bound-reduce/deck.op" 19035
python3 -m http.server 19034 --bind 127.0.0.1 --directory "$proof/site-after"
```

```sh
for size in wide narrow; do
  node "$bench/replay.mjs" http://127.0.0.1:19032 "$proof/bound-before/deck.op" "$proof/web-before-$size" "$size" motion
  node "$bench/replay.mjs" http://127.0.0.1:19033 "$proof/bound-after/deck.op" "$proof/web-after-$size" "$size" motion
  node "$bench/replay.mjs" http://127.0.0.1:19035 "$proof/bound-reduce/deck.op" "$proof/web-reduce-$size" "$size" reduce
done
node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:19034 "$proof/r15-play" --play-only
OPENPENCIL_R32_NATIVE_OUT="$proof/native" cargo test --locked --offline \
  -p op-host-native --features gl-host --test r27_presentation --test r32_presentation_zoom -- --nocapture

node docs/testing/r27-presentation/openpencil-replay.mjs http://127.0.0.1:19033 \
  "$proof/bound-after/deck.op" "$proof/r27-save" after
# Stop the 19033 daemon, then restart it on that very same saved copy.
bash "$bench/serve.sh" "$proof/site-after" "$proof/bound-after/deck.op" 19033 reopened
node docs/testing/r27-presentation/openpencil-replay.mjs http://127.0.0.1:19033 \
  "$proof/bound-after/deck.op" "$proof/r27-reopened" reopened
```

`r32_presentation_zoom` samples real Skia through `WidgetHostNative` with controlled host timestamps. It is not a macOS or Windows window test. Compare raw trace and screenshot timing without sending any input or making a network request by running `bash "$bench/recompute.sh" /path/to/unpacked-r32-raw /new/results`. Each run contains trusted events, real compositor PNGs and viewport metadata. `geometry.json` pairs the cast trace with stable full-DPR PNG bounds, and `gate.json` adds the bridge and selected editor-pixel checks. The raw archive is local only. The report links a subset of unchanged captures for review.
