# Replaying the R37 Deck handoff

[Findings and screenshot pairs](report.md) · [Derived gate](evidence/gate.json) · [Unmodified editable scratch source](../r27-presentation/two-slides.op)

Use Chrome with WebGL 2, Node with `fetch` and `WebSocket`, Python 3 and the repo's offline Rust/Wasm toolchain. `R11_CHROME` can point at an alternate Chrome binary. The scripts create isolated Chrome profiles and use trusted browser input, not a displayed OS window. Run each lane separately if comparing timings.

## Public reference

`pen-reference.mjs` starts from an anonymous blank `untitled.pen` in the public Web editor, turns networking off before creating two frames and editable markers, and never saves or signs in. Do not substitute an existing or authenticated session if the anonymous flow becomes unavailable. It draws at the wide size before resizing the narrow lane.

```sh
bench="$PWD/docs/testing/r37-deck-handoff"
r32="$PWD/docs/testing/r32-presentation-camera"
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r37.XXXXXX")
for size in wide narrow; do
  node "$bench/pen-reference.mjs" "$proof/pen-$size" "$size"
done
```

## OpenPencil release lanes

Use a local, clean checkout at `34b94d2e2` for `base` and this revision for the fixed lane. Both use the pinned Jian and the same CanvasKit assets. Stage from the repo root. The release module and observer on the two lanes are kept separate.

```sh
base=/absolute/path/to/the/local-baseline-checkout
bash "$r32/stage.sh" "$proof/site-before" "$base"
bash "$r32/stage.sh" "$proof/site-after"
for lane in before after; do
  mkdir "$proof/bound-$lane"
  cp docs/testing/r27-presentation/two-slides.op "$proof/bound-$lane/deck.op"
done
```

Start the loopback processes in three separate terminals, with the paths set in each terminal. The daemon serves product file bindings, including read-only canonical-document checks from the runner. The static site is only for the repo's unmodified R15 authoring-clock fixture and replay.

```sh
bash "$r32/serve.sh" "$proof/site-before" "$proof/bound-before/deck.op" 19037
bash "$r32/serve.sh" "$proof/site-after" "$proof/bound-after/deck.op" 19038
python3 -m http.server 19040 --bind 127.0.0.1 --directory "$proof/site-after"
```

```sh
for size in wide narrow; do
  node "$bench/replay.mjs" http://127.0.0.1:19037 "$proof/bound-before/deck.op" "$proof/web-before-$size" "$size" before
  node "$bench/replay.mjs" http://127.0.0.1:19038 "$proof/bound-after/deck.op" "$proof/web-after-$size" "$size" after
  node "$bench/replay.mjs" http://127.0.0.1:19038 "$proof/bound-after/deck.op" "$proof/web-after-reduce-$size" "$size" after --reduce
done
node "$bench/replay.mjs" http://127.0.0.1:19037 "$proof/bound-before/deck.op" "$proof/web-before-reduce" wide before --reduce
node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:19040 "$proof/r15-play" --play-only

node docs/testing/r27-presentation/openpencil-replay.mjs http://127.0.0.1:19038 "$proof/bound-after/deck.op" "$proof/save" after
# Stop only your 19038 scratch server, then restart it on the saved copy.
bash "$r32/serve.sh" "$proof/site-after" "$proof/bound-after/deck.op" 19038 reopened
# In the runner terminal, use the reopened daemon without another Save.
node docs/testing/r27-presentation/openpencil-replay.mjs http://127.0.0.1:19038 "$proof/bound-after/deck.op" "$proof/reopen" reopened
```

The probes observe trusted DOM inputs, the existing bridge submits, original browser rAF timestamps and the actual CanvasKit or Pen compositor pixels. `Page.startScreencast` downscales to a bounded size and can skip frames. Stable PNGs are full viewport DPR. No rAF or bridge counter is a visible FPS measurement.

### Optional stack attribution on the reduced-motion baseline

This is a **different named release package** used solely to observe the call stack. Do not time it against the stock runs or apply the named indices to merely similar Wasm. The initial late completion is opportunistic and may not occur on every run.

```sh
bash docs/testing/r15-play-frame-owner/stage.sh "$proof/stack-stage" "$base"
mv "$proof/stack-stage/names" "$proof/site-named"
named="$proof/site-named"
cp "$named/r15-probe.js" "$named/pkg/r32-r15-probe.js"
cp "$named/r15-manifest.json" "$named/pkg/r32-probe-manifest.json"
sed 's@src="/r15-probe.js"@src="/pkg/r32-r15-probe.js"@' "$named/index.html" > "$named/r32-index.html"
bash "$r32/serve.sh" "$named" "$proof/bound-before/deck.op" 19039
# In another terminal
node "$bench/replay.mjs" http://127.0.0.1:19039 "$proof/bound-before/deck.op" "$proof/baseline-attribution" wide before --reduce --stacks
```

## Native raster and recomputation

The native test runs the real host and Skia at 2× with controlled host times. It is not a desktop window, a hardware swap timing, or an OS fullscreen test.

```sh
OPENPENCIL_R37_NATIVE_OUT="$proof/native" cargo test --locked --offline \
  -p op-host-native --features gl-host --test r27_presentation --test r32_presentation_zoom \
  --test r37_deck_handoff -- --nocapture
cargo test --locked --offline --no-fail-fast -p op-editor-core -p op-editor-ui -p op-preview-core \
  -p op-host-web -p op-host-native --lib --features op-host-web/canvaskit,op-host-native/gl-host
```

For replaying the included local raw archive, unpack into a separate directory and point `proof` there. The first step takes a few minutes to examine lossless PNG pixels. The second uses the actual R15 clock, rAF, and pixel receipts, and checks R37's exact stable matching pairs. The named trace is optional. Neither step needs a live browser or a server.

```sh
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/measure.py" "$proof/geometry.json" \
  "$proof/pen-wide" "$proof/pen-narrow" "$proof/web-before-wide" "$proof/web-before-narrow" \
  "$proof/web-before-reduce" "$proof/web-after-wide" "$proof/web-after-narrow" \
  "$proof/web-after-reduce-wide" "$proof/web-after-reduce-narrow"
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/verify.py" "$proof" "$proof/geometry.json" "$proof/gate.json"
```
