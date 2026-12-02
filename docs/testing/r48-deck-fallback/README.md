# R48 · Replaying an unselected Deck launch

[Findings and decision](report.md) · [Captured screenshots](evidence/) · [Trace archive](evidence/traces.tar.gz)

Use Node with a WebSocket implementation (Node 24 was used), a local Chrome, and the repository's normal offline Rust/wasm-bindgen build cache. Set `R11_CHROME` if Chrome is not at the default macOS path. Run these commands from the worktree root. The launchers only accept disposable fixture copies and bind to loopback.

## Recompute the captured evidence

```sh
r48=docs/testing/r48-deck-fallback
raw="$(mktemp -d "${TMPDIR:-/tmp}/op-r48-traces.XXXXXX")"
tar -xzf "$r48/evidence/traces.tar.gz" -C "$raw"
node "$r48/analyze.mjs" "$raw" > "$raw/recomputed.json"
node "$r48/analyze.mjs" "$raw" --summary > "$raw/summary.json"
cmp "$raw/summary.json" "$r48/evidence/summary.json"
jq '.references | del(.cases)' "$raw/recomputed.json"
jq '.film' "$raw/recomputed.json"
```

The archive contains the original input and screencast timestamp manifests, sampled rectangles, compositor-screenshot pixel measurements, CanvasKit bridge receipts, environment and build manifests, library/integration logs, and the saved disposable sample. Selected full-size DPR 2 PNGs are checked in beside it. The PNG sequence from every cast is not checked in. Each replay writes the full local sequence. All time data is browser/compositor or host instrumentation, not display scan-out.

## Create fresh anonymous reference decks

```sh
r48=docs/testing/r48-deck-fallback
work="$(mktemp -d "${TMPDIR:-/tmp}/op-r48.XXXXXX")"
for name in west east; do
  for size in wide narrow; do
    node "$r48/pen-reference.mjs" "$work/pen-$name-$size" "$name" "$size"
    node "$r48/pen-reference.mjs" "$work/control-$name-$size" "$name" "$size" --controls
    node "$r48/pen-reference.mjs" "$work/sweep-$name-$size" "$name" "$size" --sweep
  done
done
```

The standalone Chrome profile opens only the public app's anonymous blank-design flow. It switches offline before creating the frames, never reads a pre-existing draft and never uses an account. Stop if the public UI no longer offers this entry. The script drives the real controls and reads their accessibility state. The rectangle decoder only sees colors from a screenshot. The exact Pen UI is date-dependent.

## Release CanvasKit before/after

Stage `72fbabefd` from a separate local copy and the R48 code commit from this worktree. Do not switch the integrated branch where other work is running. Example for one east lane on the candidate:

```sh
r48=docs/testing/r48-deck-fallback
work="$(mktemp -d "${TMPDIR:-/tmp}/op-r48.XXXXXX")"
node "$r48/fixtures.mjs" --check
bash docs/testing/r32-presentation-camera/stage.sh "$work/site"
mkdir "$work/east"
cp "$r48/east.op" "$work/east/deck.op"
bash "$r48/serve.sh" "$work/site" "$work/east/deck.op" 19051 east
```

In a second shell with the same `work` path:

```sh
node "$r48/replay.mjs" http://127.0.0.1:19051 "$work/east/deck.op" "$work/pair-fixed-east-wide" east wide --fixed
node "$r48/replay.mjs" http://127.0.0.1:19051 "$work/east/deck.op" "$work/pair-fixed-east-narrow" east narrow --fixed
node "$r48/replay.mjs" http://127.0.0.1:19051 "$work/east/deck.op" "$work/reduce-east-narrow" east narrow --fixed --reduce
node "$r48/replay.mjs" http://127.0.0.1:19051 "$work/east/deck.op" "$work/compat-east-wide" east wide --fixed --compat
```

Repeat for west with that fixture and a separate bound server. On the baseline, use `pair-base-*` output names and omit `--fixed`. The two fixed viewport pairs are 1298×1029×2 and 820×900×2. The launch comparisons use the same calibrated path in both builds, including a visible rim and its inverse when the camera is blank. The loopback document endpoint is read-only in the replay. Real arrows and Undo make and revert the only edits. For Save, run `--fixed --case=gap-last-c --save` last on a separate copy. Start a **fresh daemon** on a copy of those saved bytes with `serve.sh … east --reopened`, then run `replay.mjs … east narrow --fixed --reopened`.

## Native Skia and authored Play

```sh
OPENPENCIL_R48_NATIVE_OUT=/tmp/op-r48-native-pixels cargo test --locked --offline \
  -p op-host-native --features gl-host \
  --test r27_presentation --test r32_presentation_zoom --test r37_deck_handoff \
  --test r43_deck_launch --test r48_deck_fallback
cargo test --locked --offline --no-fail-fast \
  -p op-editor-core -p op-editor-ui -p op-preview-core -p op-host-web -p op-host-native \
  --lib --features op-host-web/canvaskit,op-host-native/gl-host
```

For the unchanged route, serve the candidate release stage directly with `python3 -m http.server 19052 --bind 127.0.0.1 --directory "$work/site"`. Run `node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:19052 "$work/r15-play" --play-only`. This is the original interactive Shader/SVG/mask fixture with its own clocks, not an animated Deck surrogate.
