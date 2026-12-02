# Replaying the Deck launch and return matrix

[Results and limits](report.md) · [Scratch `.op`](two-positions.op) · [Derived observations](evidence/observations.json)

Use the repo's offline Rust/Wasm toolchain, Python 3, Node with `fetch` and `WebSocket`, and Chrome with CanvasKit WebGL. `R11_CHROME` selects another Chrome binary. Each reference or product run starts its own Chrome profile. The traces are headless compositor captures with trusted browser inputs, not physical monitor or OS-window recordings.

## Public reference

The reference runner draws a frame, duplicates it and edits B's position and dimensions through Pen's actual inspector. It uses only a blank anonymous public draft and sets the tab offline before writing. Do not substitute a signed-in tab or an existing file if the scratch route is unavailable. The two differ in aspect so stable stage pixels identify the slide without reading private objects. At each width the runner uses the real Slides card, zoom preset and wheel pan to place the camera, then independently chooses a different frame in Layers. It captures rail Present, top-bar Start presentation, and Meta/Ctrl+Enter separately.

```sh
bench="$PWD/docs/testing/r43-deck-launch"
r32="$PWD/docs/testing/r32-presentation-camera"
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r43.XXXXXX")
for size in wide narrow; do
  node "$bench/pen-reference.mjs" "$proof/pen-$size" "$size"
  node "$bench/pen-reference.mjs" "$proof/pen-controls-$size" "$size" --no-selection-controls
done
```

## File-bound release CanvasKit

Stage a clean local `1ec7c5ef9` checkout and the fixed revision. Start the loopback daemons and static R15 lane in separate terminals with the paths set in each. Only the scratch copy used by `--save` is written. All verification reads from the same daemon that backs the editor.

```sh
base=/absolute/path/to/local-baseline-checkout
bash "$r32/stage.sh" "$proof/site-before" "$base"
bash "$r32/stage.sh" "$proof/site-after"
for lane in before after; do
  mkdir "$proof/bound-$lane"
  cp "$bench/two-positions.op" "$proof/bound-$lane/deck.op"
done

bash "$bench/serve.sh" "$proof/site-before" "$proof/bound-before/deck.op" 19043
bash "$bench/serve.sh" "$proof/site-after" "$proof/bound-after/deck.op" 19044
python3 -m http.server 19045 --bind 127.0.0.1 --directory "$proof/site-after"
```

```sh
for size in wide narrow; do
  node "$bench/replay.mjs" http://127.0.0.1:19043 "$proof/bound-before/deck.op" "$proof/web-before-$size" "$size" before
  node "$bench/replay.mjs" http://127.0.0.1:19044 "$proof/bound-after/deck.op" "$proof/web-reduce-$size" "$size" after --reduce
done
node "$bench/replay.mjs" http://127.0.0.1:19044 "$proof/bound-after/deck.op" "$proof/web-after-wide" wide after
node "$bench/replay.mjs" http://127.0.0.1:19044 "$proof/bound-after/deck.op" "$proof/web-after-narrow" narrow after --save
node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:19045 "$proof/r15-play" --play-only

# Restart only your 19044 daemon against the scratch copy just saved.
bash "$bench/serve.sh" "$proof/site-after" "$proof/bound-after/deck.op" 19044 reopened
node "$bench/replay.mjs" http://127.0.0.1:19044 "$proof/bound-after/deck.op" "$proof/reopened" narrow reopened
```

## Native and local recomputation

The real native host uses controlled host time and Skia raster at DPR 2. The test samples pixels that distinguish the two boards, calls the actual pan and rail buttons, and exercises editing history from the returned canvas.

```sh
OPENPENCIL_R43_NATIVE_OUT="$proof/native" cargo test --locked --offline -p op-host-native \
  --features gl-host --test r43_deck_launch --test r37_deck_handoff \
  --test r27_presentation --test r32_presentation_zoom -- --nocapture
cargo test --locked --offline --no-fail-fast -p op-editor-core -p op-editor-ui -p op-preview-core \
  -p op-host-web -p op-host-native --lib --features op-host-web/canvaskit,op-host-native/gl-host

PYTHONDONTWRITEBYTECODE=1 python3 "$bench/summarize.py" "$proof/observations.json" \
  "$proof/pen-wide" "$proof/pen-narrow" "$proof/pen-controls-wide" "$proof/pen-controls-narrow" \
  "$proof/web-before-wide" "$proof/web-before-narrow" "$proof/web-after-wide" "$proof/web-after-narrow" \
  "$proof/web-reduce-wide" "$proof/web-reduce-narrow" "$proof/reopened" --workers 4
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/verify.py" "$proof" "$proof/observations.json"
```

The pixel analysis uses the published toolbar zoom reading and the white planes in the unobscured editor strip. A side panel can cut off the true x edge, and the capture leaves this edge unknown. Stable stage identity uses the white rectangle's aspect, independent of the editor selection. Bridge submits, rAF and compositor PNGs are separate observations. Do not equate any of them with displayed FPS.
