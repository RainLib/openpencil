# R63 · Replay the top-bar tooltip

[Decision and observations](report.md) · [Computed receipts](evidence/summary.json) · [Raw trace archive](evidence/traces.tar.gz)

Commands run from this worktree with the existing offline Cargo and
wasm-bindgen caches, Node with built-in WebSocket, Python 3, and a local Chrome
(`R11_CHROME` can override the executable). All paid/login flows are excluded.
The editor servers are loopback only and require disposable copies of the
editable [east Deck](../r48-deck-fallback/east.op). Neither reference nor
product replays touch an existing browser profile.

## Reference

```sh
r63="$PWD/docs/testing/r63-topbar-tooltip"
work="$(mktemp -d "${TMPDIR:-/tmp}/op-r63.XXXXXX")"
for size in wide narrow; do
  node "$r63/pen-reference.mjs" "$work/pen-$size-dark" "$size" dark
  node "$r63/pen-reference.mjs" "$work/pen-$size-light" "$size" light --reverse
done
node "$r63/pen-reference.mjs" "$work/pen-warm-boundary" wide dark --interaction
node "$r63/pen-reference.mjs" "$work/pen-film-wide-dark" wide dark --film
python3 "$r63/film_pixels.py" "$work/pen-film-wide-dark"
```

Each public Pen replay loads the anonymous blank editor, goes offline,
creates a Frame with browser input, and picks the real Settings appearance
control. Normal and emulated reduced motion are interchanged within the
same width, DPR, theme and draft. No screencast or screenshot runs during
the timing holds. `--film` adds a separate pixel witness and
`--interaction` measures the gap and interrupted entrance. Stop if the
anonymous route is unavailable instead of signing in.

## Before and after on release CanvasKit

Use the R58 delivery (`2b3be4b89`) as an existing local baseline checkout,
with its pinned submodules. The R63 branch is the candidate.

```sh
baseline=/absolute/path/to/local-2b3be4b89-checkout
stage="$PWD/docs/testing/r32-presentation-camera/stage.sh"
r48="$PWD/docs/testing/r48-deck-fallback"
bash "$stage" "$work/site-base" "$baseline"
bash "$stage" "$work/site-fixed"
mkdir "$work/base" "$work/fixed"
cp "$r48/east.op" "$work/base/deck.op"
cp "$r48/east.op" "$work/fixed/deck.op"
```

In separate shells with the same variables, start the two file-bound sites.

```sh
bash "$r63/serve.sh" "$work/site-base" "$work/base/deck.op" 19358
bash "$r63/serve.sh" "$work/site-fixed" "$work/fixed/deck.op" 19360
```

In the test shell, run the serial browser controls. Each mode gets a fresh
browser/profile, so state from a previous keyboard activation cannot bias
the pointer-arrival measurement.

```sh
for size in wide narrow; do
  for theme in dark light; do
    for mode in normal reduce; do
      node "$r63/product-replay.mjs" http://127.0.0.1:19358 "$work/base/deck.op" \
        "$work/base-$size-$theme-$mode" "$size" "$theme" --mode="$mode"
      node "$r63/product-replay.mjs" http://127.0.0.1:19360 "$work/fixed/deck.op" \
        "$work/fixed-$size-$theme-$mode" "$size" "$theme" --mode="$mode" --fixed
    done
  done
done
node "$r63/product-replay.mjs" http://127.0.0.1:19360 "$work/fixed/deck.op" \
  "$work/fixed-film-wide-dark" wide dark --fixed --film
python3 "$r63/film_pixels.py" "$work/fixed-film-wide-dark"
node "$r63/product-replay.mjs" http://127.0.0.1:19360 "$work/fixed/deck.op" \
  "$work/fixed-zh-narrow" narrow dark --fixed --mode=reduce --locale=zh-CN --quick
```

The observer piggybacks on R58's real `beginFrame/endFrame` and native rAF
timestamps. It records paint arguments and trusted browser event delivery.
It does not supply timestamps or render independently of the app. Separate
PNG frames witness pixels, not display scan-out.

The optional shadow diagnostic is not the shipped skin. Stage
`e4465d3d1` from an existing local checkout, run `prepare.py` on the
disposable stage, and make a second local copy. Run
`python3 "$r63/shadow-control.py" "$work/shadow-control-site"` on that copy
only, then serve and film each site as above. The control omits only the
small Play tooltip blur from the JavaScript bridge. Its Wasm, input, and
Deck are unchanged. The layered contour variant is preserved in the raw
film receipts as a rejected experiment, not a product result.

## Other product routes

The R54 and R48 controls use the same byte-identical fixture, preferably
bound to a separate local daemon on port 19363.

```sh
mkdir "$work/regression"
cp "$r48/east.op" "$work/regression/deck.op"
bash "$r48/serve.sh" "$work/site-fixed" "$work/regression/deck.op" 19363 east
```

In the test shell:

```sh
for size in wide narrow; do
  node "$r48/replay.mjs" http://127.0.0.1:19363 "$work/regression/deck.op" \
    "$work/r54-$size" east "$size" --fixed --r54=composition --case=blank-split-certified
done
node "$r48/replay.mjs" http://127.0.0.1:19363 "$work/regression/deck.op" \
  "$work/r48-compat" east narrow --fixed --compat
```

Serve the candidate's static root with
`python3 -m http.server 19362 --bind 127.0.0.1 --directory "$work/site-fixed"`,
then run the original authored Shader/SVG/mask route and the existing
delayed-font and I/O actor. Stop the loopback servers after use.

```sh
r15="$PWD/docs/testing/r15-play-frame-owner"
node "$r15/replay.mjs" http://127.0.0.1:19362 "$work/r15-play" --play-only
node "$r15/asset-replay.mjs" http://127.0.0.1:19362 "$work/r15-font"
OPENPENCIL_R63_NATIVE_OUT="$work/skia" cargo test --locked --offline -p op-host-native --features gl-host \
  --test r63_top_bar_tooltip --test r48_deck_fallback --test r43_deck_launch \
  --test r37_deck_handoff --test r32_presentation_zoom --test r27_presentation
cargo test --locked --offline --no-fail-fast -p op-editor-core -p op-editor-ui -p op-i18n \
  -p op-host-web -p op-host-native --lib --features op-host-web/canvaskit,op-host-native/gl-host
```

## Recompute the included data

```sh
mkdir "$work/raw"
tar -xzf "$r63/evidence/traces.tar.gz" -C "$work/raw"
node "$r63/analyze.mjs" "$work/raw" --compact > "$work/summary.json"
cmp "$work/summary.json" "$r63/evidence/summary.json"
python3 "$r63/film_pixels.py" "$work/raw/pen-film-wide-dark"
python3 "$r63/film_pixels.py" "$work/raw/fixed-wide-dark-normal"
```

The archive retains browser input and bridge traces, environment manifests,
selected lossless screencast strips and the Rust test receipts. The separate
full-size PNGs beside it are actual output from the browsers and Native Skia.
