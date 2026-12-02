# R15 browser playback frame owner

[Results and limitations](report.md) and [current raw traces](raw-traces.tar.gz).

Run on an available Chrome with CanvasKit WebGL and a local release-build toolchain. Node needs built-in `fetch` and `WebSocket`; set `R11_CHROME` to your Chrome executable if needed. The two read-only product revisions to stage are `b5f9c9ba7` and the R15 fix commit in the report. Their repo fixtures and archived R11 data are unchanged.

```sh
bench="$PWD/docs/testing/r15-play-frame-owner"
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r15.XXXXXX")
bash "$bench/stage.sh" "$proof/before" /path/to/baseline-checkout
bash "$bench/stage.sh" "$proof/after" /path/to/fixed-checkout
```

Each output contains `stock` and `names`. Serve each as a separate **loopback-only** HTTP root with `python3 -m http.server PORT --bind 127.0.0.1 --directory /path/to/root`. In the following order, use ports 18982 (before/stock), 18984 (after/stock), 18983 (before/names), 18985 (after/names). The staged URLs must be at the root because the web mount uses absolute asset paths.

```sh
node "$bench/replay.mjs" http://127.0.0.1:18982 "$proof/before-stock-trace"
node "$bench/replay.mjs" http://127.0.0.1:18984 "$proof/after-stock-trace"
node "$bench/replay.mjs" http://127.0.0.1:18983 "$proof/before-named-trace"
node "$bench/replay.mjs" http://127.0.0.1:18985 "$proof/after-named-trace"
python3 "$bench/compare.py" "$proof/analysis" "$proof/before-stock-trace" \
  "$proof/after-stock-trace" "$proof/before-named-trace" "$proof/after-named-trace"
```

The stock runs start fresh isolated Chrome profiles, warm up the actual A→B→A flow, and record three equal-input repeats per revision at 1298×1029 CSS / DPR 2. The native browser `requestAnimationFrame` is called in a test wrapper that preserves its time and cancellation behavior, and the product's `beginFrame/endFrame` are observed without substituting rendering or modifying any clock. The observer's own rAF is outside the product; repeated product callbacks are grouped by their exact browser-assigned rAF timestamp. No screenshot is taken inside the measurement windows. Both `performance.now()` measurement bounds and the trusted DOM events are kept. The 820 ms A→B window also keeps a separately counted continuous tail so the first solo B submission is always recorded. Shader time is observed from the actual calls to the CanvasKit bridge, and screenshots come from Chrome's compositor.

The named runs build the same revisions with normal release optimization and `-C strip=none` on the final crate, then serve each matching wasm-bindgen package. They record actual Wasm stack indices and PC values at submit and request time. Names are read from **the bytes that run in that named case**. The stripped build's executable sections differ, so never attach named function indices to stock traces. Named runs are for call-path attribution, not stock submit duration comparisons.

Other checks are separate from the paired timings. The Orca probe creates its own background tab and closes it. The extra asset case only delays one local bundled font's XHR, creates a disposable PNG and browser-generated VP8 clip, then uses the ordinary drop/Play paths. It does not alter stock runs, make provider requests, or modify either document fixture.

```sh
python3 "$bench/fullscreen-orca.py" http://127.0.0.1:18982 "$proof/before-orca"
python3 "$bench/fullscreen-orca.py" http://127.0.0.1:18984 "$proof/after-orca"
node "$bench/asset-replay.mjs" http://127.0.0.1:18982 "$proof/before-assets"
node "$bench/asset-replay.mjs" http://127.0.0.1:18984 "$proof/after-assets"
```

To recalculate without Chrome, unpack the archive into an empty directory and pass the four trace roots to `compare.py`. It checks matching viewport, renderer/build inputs and fixture hashes, verifies the per-rAF duplicate owners in the before traces, rejects any repeated animation submission in the after traces, and compares the selected terminal/state pixels exactly.
