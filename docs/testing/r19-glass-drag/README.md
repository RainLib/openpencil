# R19 glass drag measurement

[Result](report.md) and [raw traces and selected screenshots](raw-traces.tar.gz).

Use the repository's offline release toolchain, a GPU-enabled Chrome and Node with WebSocket and fetch. Use clean checkouts of `9ce251e95` and the R19 fix. Pass these paths to `stage.sh`; it only writes into a fresh, test-owned output. It leaves the repository effect fixture untouched. Use `R11_CHROME` if Chrome is not at the macOS system application path.

```sh
bench="$PWD/docs/testing/r19-glass-drag"
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r19.XXXXXX")
bash "$bench/stage.sh" "$proof/base" /path/to/baseline-checkout
bash "$bench/stage.sh" "$proof/fix" /path/to/fixed-checkout
```

Serve each of `stock`, `attribution` and `gpu` as its own loopback HTTP root using `python3 -m http.server PORT --bind 127.0.0.1 --directory ROOT`. In the following commands the base uses ports 18990, 18991, 18992 and the fix uses 18993, 18994, 18995. Do not use a URL subpath. Observe sequentially to avoid deliberately sharing a GPU with another test case.

```sh
paired="$proof/paired"
for side in before after; do
  if [ "$side" = before ]; then base=18990; stage="$proof/base"; else base=18993; stage="$proof/fix"; fi
  node "$bench/run-r11.mjs" "http://127.0.0.1:$base" "$paired/$side-stock" --scene=glass-masks --no-play
  node "$bench/run-r11.mjs" "http://127.0.0.1:$((base+1))" "$paired/$side-attribution" --scene=glass-masks --no-play
  cp "$stage/attribution/r15-symbols.json" "$paired/$side-attribution/symbols.json"
  cp "$stage/attribution/r19-manifest.json" "$paired/$side-attribution/probe.json"
  node "$bench/run-r11.mjs" "http://127.0.0.1:$((base+2))" "$paired/$side-gpu" --scene=glass-masks --no-play
  cp "$stage/gpu/r19-manifest.json" "$paired/$side-gpu/probe.json"
  node "$bench/quality.mjs" "http://127.0.0.1:$((base+1))" "$paired/$side-quality"
done
python3 "$bench/analyze.py" "$paired" "$paired/summary.json"
node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:18994 "$paired/r15-play" --play-only
```

The stock lane executes the unmodified R11 replay, including warmup, identical fractional positions, the held primary mouse button, 120 samples over 108 CSS px, pan, zoom and idle. The attribution lane runs the same trajectory and observes the actual product DOM callbacks and accepted browser frame requests. R15's Wasm names are recovered only for the executable that supplied them. Capturing stacks is intentionally excluded from the stock throughput figures. The quality lane monitors the real backdrop command, selected endpoint PNG, one trusted undo, and material and mask pixels. Its synchronous readbacks are excluded from the throughput lane. The GPU lane, also separate, measures a WebGL2 timer query enclosing bridge work and polls readiness asynchronously. Timer readiness includes poll cadence and browser scheduling, and cannot be read as a GPU-present or input-to-display latency.

For independent native host comparison, not desktop present or FPS:

```sh
R11_NATIVE_SCENE=glass-masks R11_NATIVE_OUT="$paired/native" cargo test --locked --offline --release \
    -p op-host-native --features gl-host --test r11_raster_replay -- --ignored --nocapture
```

Unpack the raw archive to a test-owned directory and pass that directory and a fresh output file to `analyze.py` to recalculate the before/after results.
