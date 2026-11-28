# R58 · Top Play hover and press

[Findings](report.md) · [Computed results](evidence/summary.json) · [Raw traces](evidence/traces.tar.gz)

Run from the repository root with a local Chrome, Node with built-in WebSocket
(26.13.0 in the capture), and the normal offline Rust/wasm-bindgen cache. Set
`R11_CHROME` if using another Chrome executable. Use an existing **local**
baseline checkout at `6dfe2df79` with its pinned submodules. Do not switch the
integrated worktree while staging. Each replay opens a new headless Chrome
process and profile. The file-bound launchers require byte-identical disposable
copies of the editable [east Deck](../r48-deck-fallback/east.op).

## Release pair

```sh
r58="$PWD/docs/testing/r58-topbar-hover"
r48="$PWD/docs/testing/r48-deck-fallback"
stage="$PWD/docs/testing/r32-presentation-camera/stage.sh"
work="$(mktemp -d "${TMPDIR:-/tmp}/op-r58.XXXXXX")"
baseline=/absolute/path/to/local-6dfe2df79-checkout
bash "$stage" "$work/site-base" "$baseline"
bash "$stage" "$work/site-fixed"
mkdir "$work/base" "$work/fixed"
cp "$r48/east.op" "$work/base/deck.op"
cp "$r48/east.op" "$work/fixed/deck.op"
```

In two separate shells with the same variables, start one server per staged
site. All server routes stay on loopback. Stop the servers after the replays.

```sh
bash "$r58/serve.sh" "$work/site-base" "$work/base/deck.op" 19258
bash "$r58/serve.sh" "$work/site-fixed" "$work/fixed/deck.op" 19260
```

Run the browser lanes sequentially. The stock paired runs do not hash
draw commands or collect Wasm stacks. The digest lane adds an independently
checkable command signature without a symbolized Wasm build.

```sh
for size in wide narrow; do
  node "$r58/replay.mjs" http://127.0.0.1:19258 "$work/base/deck.op" "$work/paired-base-$size" "$size"
  node "$r58/replay.mjs" http://127.0.0.1:19260 "$work/fixed/deck.op" "$work/fixed-$size" "$size" --fixed
  node "$r58/replay.mjs" http://127.0.0.1:19258 "$work/base/deck.op" "$work/paired-base-reduce-$size" "$size" --reduce
  node "$r58/replay.mjs" http://127.0.0.1:19260 "$work/fixed/deck.op" "$work/fixed-reduce-$size" "$size" --reduce --fixed
done
node "$r58/replay.mjs" http://127.0.0.1:19258 "$work/base/deck.op" "$work/stock-control-wide" wide --reduce --fingerprint --quick
node "$r58/replay.mjs" http://127.0.0.1:19260 "$work/fixed/deck.op" "$work/fixed-fast-digest-wide" wide --reduce --fingerprint --quick --fixed
```

The controls include hover without clicking, retreat before the tooltip,
a same-row button change, a click after the tooltip, and fast presses from the
canvas and tool strip. The requested holds in the runner are not the measured
input intervals. Each trace records actual Chromium event delivery and native
rAF timestamps. The browser test checks keyboard focus, actual typed text
reaching CanvasKit, one canvas edit and its Undo, and idle without frame
submissions. Only the disposable document is loaded or edited.

## Separate stack attribution and public visual reference

```sh
bash docs/testing/r15-play-frame-owner/stage.sh "$work/named" "$baseline"
mkdir "$work/named-deck"
cp "$r48/east.op" "$work/named-deck/deck.op"
bash "$r58/serve.sh" "$work/named/names" "$work/named-deck/deck.op" 19259
```

From a second shell run the named lanes with the same variables. The stage's
manifest identifies the exact executable sections and matching symbol map.
The named build is for call paths only.

```sh
node "$r58/replay.mjs" http://127.0.0.1:19259 "$work/named-deck/deck.op" "$work/attr-tween-wide" wide --attrib --quick
node "$r58/replay.mjs" http://127.0.0.1:19259 "$work/named-deck/deck.op" "$work/attr-reduce-wide" wide --attrib --reduce --quick
node "$r58/pen-reference.mjs" "$work/pen-wide-final" wide
node "$r58/pen-reference.mjs" "$work/pen-narrow-final" narrow --reduce
```

The Pen script loads the public anonymous editor in a fresh profile and goes
offline before creating its scratch frame. Stop if the anonymous flow is no
longer available. It samples visible styles and the tooltip label, with no
account, existing draft, or private engine instrumentation.

## Related product and host checks

```sh
for size in wide narrow; do
  node "$r48/replay.mjs" http://127.0.0.1:19260 "$work/fixed/deck.op" "$work/r54-regression-$size" east "$size" --fixed --r54=composition --case=blank-split-certified
done
node "$r48/replay.mjs" http://127.0.0.1:19260 "$work/fixed/deck.op" "$work/r48-compat-narrow" east narrow --fixed --compat
```

For the authored prototype, serve the same fixed site as a stock static actor
with `python3 -m http.server 19262 --bind 127.0.0.1 --directory "$work/site-fixed"`.
The product takes the original R15 interactive fixture and recorder path:

```sh
node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:19262 "$work/r15-play" --play-only
cargo test --locked --offline -p op-host-web --lib --features canvaskit
cargo test --locked --offline -p op-host-native --lib --features gl-host top_bar_tooltip
OPENPENCIL_R48_NATIVE_OUT="$work/skia" cargo test --locked --offline -p op-host-native --features gl-host \
  --test r27_presentation --test r32_presentation_zoom --test r37_deck_handoff --test r43_deck_launch --test r48_deck_fallback
```

## Recompute from the recorded traces

```sh
mkdir "$work/raw"
tar -xzf "$r58/evidence/traces.tar.gz" -C "$work/raw"
node "$r58/analyze.mjs" "$work/raw" > "$work/full-results.json"
node "$r58/analyze.mjs" "$work/raw" --compact > "$work/summary.json"
cmp "$work/summary.json" "$r58/evidence/summary.json"
```

The archive contains raw bridge and input traces, screencast manifests,
graphics/environment and artifact receipts, and exact test logs. Selected full
compositor and Skia PNGs are beside it. A replay also retains the local capture
sequences. These traces establish submitted work and resulting pixels, not GPU
completion, physical scan-out, or display FPS.
