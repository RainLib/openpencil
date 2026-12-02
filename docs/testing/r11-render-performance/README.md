# R11 rendering replay

The [measurement report](report.md) is scoped to the integrated OpenPencil baseline. This replay changes no product code, installed editor settings, document files, export options, or backend. It needs local release-build dependencies, `wasm-bindgen`, Python 3, a version of Node with native `WebSocket` and `fetch`, and Chrome with a usable CanvasKit WebGL surface. Set `R11_CHROME` to the executable if it is not the macOS system installation. Set the release Chrome and native runs off sequentially to avoid sharing their workload.

From the repository root, stage a loopback-only copy of the real editor mount. Choose a fresh output directory for each run. The optional `--smoke` switch is a single 30-tick wiring check, never a performance capture.

```sh
bench=docs/testing/r11-render-performance
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r11.XXXXXX")
bash "$bench/stage.sh" "$proof/site"
python3 -u -m http.server 18979 --bind 127.0.0.1 --directory "$proof/site" >"$proof/server.log" 2>&1 &
r11_server=$!
trap 'kill "$r11_server"' EXIT
node "$bench/replay.mjs" http://127.0.0.1:18979 "$proof/chrome" --no-play
node "$bench/replay.mjs" http://127.0.0.1:18979 "$proof/chrome-play" --play-only
R11_NATIVE_OUT="$proof/native" cargo test --locked --offline --release \
  -p op-host-native --features gl-host --test r11_raster_replay -- --ignored --nocapture
python3 "$bench/analyze.py" --require-full "$proof/analysis" "$proof/chrome" "$proof/chrome-play" "$proof/native"
```

The Browser driver refuses a non-loopback origin or a non-GPU CanvasKit canvas. The test page uses the real `op_host_web.mount_ck` and a local asset bundle. Any CDN request from the test page is disallowed by its CSP. The staged bridge wrapper records around real target `beginFrame/endFrame` and counts only a few effect calls. It does not replace the editor scheduler, drawing API, renderer, or CanvasKit configuration. Document loading uses a test-only `DataTransfer` to the existing drop handler. CDP's real input path delivers subsequent gestures with `isTrusted=true`. CDP response times are kept as provenance and never counted as paint or input-to-present timings. All screen coordinates are CSS pixels. `--scene=glass-masks` and `R11_NATIVE_SCENE=glass-masks` isolate a workload for debugging.

Optionally run `python3 "$bench/orca_smoke.py" http://127.0.0.1:18979 "$proof/orca"` with an available Orca embedded browser (run it **outside** timing windows). It makes and closes its own test tab, and records three middle-button moves and screenshots, not benchmark timing. The main Chrome headless replay already tests trusted input and the real compositor's captured pixels, not the macOS display scanout.

For separate visual checks outside the timing window, run `node "$bench/replay.mjs" http://127.0.0.1:18979 "$proof/chrome-active-pixels" --active-pixels` for the held-gesture blur and mask probes. Use `swift "$bench/resample-native.swift" "$proof/native" >"$proof/native-ordinary-pixels.json"` on macOS to resample the ordinary effects PNGs from the complete local native run. That script uses the canonical viewport rather than inferring zoom from a board partially clipped by the Inspector.

## Workloads and output

- `workload.json` records the exact viewport, DPR, gestures, anchors, and expected probe pixels. Pan and drag use the same displacements in every case. Hits intentionally target different authored content, listed in the report. The magnification anchor and signed wheel excursion are shared. Native invokes the corresponding host pinch API and editor press/move/release; it enforces canonical node/camera edits in addition to sampled pixels.
- Each `…/trace.json` contains timestamps in its own clock domain, not synchronized across Chrome, Node, and native `Instant`. The Browser throughput trials carry before/after composited PNGs. Native writes before, last active raster, and settled PNGs for each case. The Play path uses actual replay, route, and return clicks. Design gestures are reverted by reopening the local staged fixture between trials, never by touching files.
- `environment.json` and the staged manifest hold browser identity, CanvasKit backend/context options, GPU evidence, viewport/backing dimensions, build and fixture SHA-256s. The native workload trace records Skia raster, viewport, simulated input time, canonical changes, cache deltas, and quality checks. The two measurement layers cannot be used as a direct engine speed ratio.
- `per-run.csv` gives `n`, p50, p95, p99 in milliseconds for each repeat and metric. `summary.json` pools observations and keeps per-run audit counts. A missing percentile means no sample, not zero cost. Reported percentiles select rank `ceil(n*q)` from raw values. With three one-event pixel samples, p95/p99 both equal the maximum and are not stable latency estimates.

The checked-in `raw-traces.tar.gz` has the original JSON data for the report. To recompute without Chrome or Skia, unpack it into a fresh directory and run `analyze.py --require-full <out> <dir>/chrome <dir>/chrome-play <dir>/native`. The full run, including all PNGs, is available at the local evidence path in the report. The script accepts that data as well.
