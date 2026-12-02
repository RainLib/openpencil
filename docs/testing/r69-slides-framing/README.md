# R69 · Slides row framing

[Decision and limits](report.md) · [Measured coordinates](evidence/summary.json) ·
[Input and raster receipts](evidence/traces.tar.gz) · [R15 control](evidence/play-control.json)

The replays use the existing synthetic [A/C/B deck](../r48-deck-fallback/east.op)
and the [editable portrait control](portrait.op). The browser starts a new
profile for every lane. Use Node with WebSocket, Chrome, and the existing
offline Cargo/wasm-bindgen caches. `R11_CHROME` and
`OPENPENCIL_CHROME_BIN` can point to the same Chrome executable if it is
not in the default location.

## Collect both browsers

Run from the repository root. Use a local checkout of `0fc4ea2ba` for the
baseline, with its pinned submodules, and the R69 checkout for the candidate.
Do not use a personal document or browser profile. The Pen replay stops if
the anonymous blank route is not available and goes offline before drawing.

```sh
audit="$PWD/docs/testing/r69-slides-framing"
stage="$PWD/docs/testing/r32-presentation-camera/stage.sh"
work="$(mktemp -d "${TMPDIR:-/tmp}/op-r69.XXXXXX")"
baseline=/absolute/path/to/local-0fc4ea2ba-checkout
bash "$stage" "$work/site-base" "$baseline"
bash "$stage" "$work/site-final"
cargo build --locked --offline -p op-host-web-server

for probe in original-wide original-narrow portrait-wide portrait-narrow portrait-holdout; do
  size="${probe#*-}"
  shape="${probe%-*}"
  node "$audit/pen-reference.mjs" "$work/pen-exact-$probe" "$size" "$shape"
  node "$audit/product-replay.mjs" "$work/site-base/pkg" "$work/base-exact-$probe" "$size" "$shape" before
  node "$audit/product-replay.mjs" "$work/site-final/pkg" "$work/final-$probe" "$size" "$shape" after
done
node "$audit/analyze.mjs" "$work" > "$work/summary.json"
```

The product replay manages its disposable daemon, scratch file and
downloads itself. The public replay creates the geometry through the real
Frame tool, keyboard duplication and Inspector field edits, then toggles
the real Slides and Inspector controls. The instrumented pointer and
wheel events are from Chrome, not page-dispatched substitutes; the saved
envelopes are decoded from each actual compositor PNG.

## Native and unchanged routes

```sh
OPENPENCIL_R60_NATIVE_OUT="$work/native-final" OPENPENCIL_R48_NATIVE_OUT="$work/native-blank-final" \
  cargo test --locked --offline -p op-host-native --features gl-host \
    --test r60_slides_rail --test r48_deck_fallback -- --nocapture
cargo test --locked --offline -p op-editor-ui --lib widgets::slides_panel_flow
python3 tools/check-duplication.py
bash tools/check-widget-boundary.sh
node docs/testing/r66-slides-selection/replay.mjs "$work/site-final/pkg" "$work/r66-verify" verify
```

For the web blank-return and navigation controls, start the existing R48
daemon helper on a new copy of the original fixture and keep it running in
its own shell. Use free loopback ports.

```sh
r48="$PWD/docs/testing/r48-deck-fallback"
mkdir "$work/blank"
cp "$r48/east.op" "$work/blank/deck.op"
bash "$r48/serve.sh" "$work/site-final" "$work/blank/deck.op" 19469 east
```

```sh
for size in wide narrow; do
  node "$r48/replay.mjs" http://127.0.0.1:19469 "$work/blank/deck.op" \
    "$work/blank-$size" east "$size" --fixed --r54=composition --case=blank-split-certified
done
node "$r48/replay.mjs" http://127.0.0.1:19469 "$work/blank/deck.op" \
  "$work/compat-narrow" east narrow --fixed --compat
```

Serve the baseline and candidate static stages on separate loopback ports
with `python3 -m http.server PORT --bind 127.0.0.1 --directory /stage`
and run the unchanged routed Shader/SVG/mask Play replay serially.

```sh
play="$PWD/docs/testing/r15-play-frame-owner/replay.mjs"
node "$play" http://127.0.0.1:19470 "$work/play-base" --play-only
node "$play" http://127.0.0.1:19471 "$work/play-final" --play-only
python3 "$audit/check-play.py" "$work/play-base" "$work/play-final"
```

To recompute without network access, unpack the raw receipts and point the
same analyzers at that directory.

```sh
mkdir "$work/raw"
tar -xzf "$audit/evidence/traces.tar.gz" -C "$work/raw"
node "$audit/analyze.mjs" "$work/raw" > "$work/recomputed.json"
cmp "$work/recomputed.json" "$audit/evidence/summary.json"
python3 "$audit/check-play.py" "$work/raw/play-base" "$work/raw/play-final" > "$work/play.json"
cmp "$work/play.json" "$audit/evidence/play-control.json"
```
