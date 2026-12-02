# R24 glass drag phase replay

[Findings](report.md) · [Local raw traces and screenshots](../../pen-dev-audit/r24-drag-phase/raw-traces.tar.gz) · [Recomputed summary](summary.json)

Use a clean local `07b739fa4`-based checkout containing these scripts, the offline Rust/Wasm toolchain, and a GPU-enabled Chrome. `R11_CHROME` overrides the default macOS Chrome executable. Node needs built-in `fetch` and `WebSocket`. The analysis uses the Python standard library. Use the same machine, compositor mode, viewport, DPR and Chrome when comparing runs. Leave other GPU test runs idle.

```sh
bench="$PWD/docs/testing/r24-drag-phase"
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r24.XXXXXX")
bash "$bench/stage.sh" "$proof/site"
```

Serve `site/phase` and `site/gpu` as separate loopback roots using `python3 -m http.server PORT --bind 127.0.0.1 --directory ROOT`. Below they use ports 19024 and 19025. The read-only `.op` copy is served at its original hash. Stage observers only rewrite disposable bindgen JS and add R19's test scripts. They do not substitute the product Wasm or CanvasKit. There are no provider requests or user files.

```sh
node "$bench/replay.mjs" http://127.0.0.1:19024 "$proof/paired-trace"
node "$bench/replay.mjs" http://127.0.0.1:19024 "$proof/paired-plain" --lane=plain
node "$bench/replay.mjs" http://127.0.0.1:19025 "$proof/paired-gpu" --lane=gpu --modes=early,late,sweep --once
node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:19024 "$proof/play" --play-only
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/verify-play.py" "$proof/play" > "$proof/play-summary.json"
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/analyze.py" "$proof/analysis" \
  "$proof/paired-trace" "$proof/paired-plain" "$proof/paired-gpu"
```

The trace and no-trace controls rotate the four cases across three repetitions. Every case sends the same trusted held drag. `free` preserves R11's 60 Hz open-loop pacing. `early` and `late` schedule near +2.5 and +12.5 ms on the observed Chromium clock. `sweep` advances by roughly one full period over the 120-step route, so it spans one extra refresh period. The driver never passes CDP an event timestamp or controls Chromium BeginFrames. Only the measured `InputLatency::MouseMove` originals (DOM timestamps in the no-trace controls) describe the achieved phase. The separate one-trial-per-phase GL timer leg is never used as a compositor or input scheduling trace. `--modes=early --once --pilot` is a quick trace discovery run with two extra Chromium categories.

Run sequentially. The driver samples other headless Chrome processes outside gesture windows and waits before running if one is seen. If detected afterwards the attempt is stored under `excluded/` and replayed, at most three attempts per case. It does not stop unrelated processes. This avoids known concurrency but cannot prove GPU exclusivity, nor does it monitor every moment of the gesture. Do not use the excluded recordings as performance comparisons.

Unpack the local audit recording to recalculate without Chrome. It has SHA-256 `6b03c1e102c34cd3ee0c0fd8de2634312e2f3292d8ddd6580ac10134f708b1df`. `record.json` contains raw browser-clock and bridge observations (including selected geometry, input times, undo, idle and pixel checks). `chromium.json.gz` is the original trace stream from the browser. Do not parse Chromium's 64-bit trace IDs as JavaScript numbers. The analyzer locates the actual renderer thread using `performance.mark` and retains exact main, surface, display and input IDs. The `*.detail.json.gz` files it emits list the joined timestamps and one row per missing logical slot. `summary.json` contains nearest-rank P50/P95/P99 and counts per trial and pooled lane. If the local recording is absent, capture three lanes using the commands above.

```sh
archive=$(mktemp -d "${TMPDIR:-/tmp}/op-r24-traces.XXXXXX")
tar -xzf "${OP_R24_ARCHIVE:-$bench/../../pen-dev-audit/r24-drag-phase/raw-traces.tar.gz}" -C "$archive"
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/analyze.py" "$archive/recalculated" \
  "$archive/paired-trace" "$archive/paired-plain" "$archive/paired-gpu"
cmp "$bench/summary.json" "$archive/recalculated/summary.json"
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/verify-play.py" "$archive/play" > "$archive/play-recalculated.json"
cmp "$archive/play-summary.json" "$archive/play-recalculated.json"
```
