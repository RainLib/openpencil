# R27 presentation replay

[Findings](report.md) · [Local raw Chrome and Skia evidence](../../pen-dev-audit/r27-presentation/raw-evidence.tar.gz) · [Recomputed frame geometry](geometry.json)

The tests create their own editable two-slide deck. `two-slides.op` contains two 640×420 frames on one document page, plus an empty document page to distinguish document navigation from slide navigation. Each slide has a 220×120 grey editable rectangle at a different position. The public Pen replay draws the same two rectangles and frames by mouse in a fresh anonymous browser. Internet access is disabled in that browser before the first edit. Do not substitute an existing Pen workspace or sign in if the public entry stops working.

Use Node with built-in `fetch` and `WebSocket`, the offline Rust/Wasm toolchain, and Chrome with CanvasKit WebGL. `R11_CHROME` overrides the default executable. All timed observations use real Chrome screencast frames and trusted Chrome input. The observer neither replaces `requestAnimationFrame` nor changes the app clock. The raw screencast is smaller than the viewport and can skip frames. Use the full DPR 2 PNGs for settled geometry.

```sh
bench="$PWD/docs/testing/r27-presentation"
proof=$(mktemp -d "${TMPDIR:-/tmp}/op-r27.XXXXXX")
node "$bench/pen-reference.mjs" "$proof/pen-reference"

# Stage the baseline in a clean local 0e017bd29 checkout with the same command.
bash docs/testing/r11-render-performance/stage.sh "$proof/site-after"
mkdir "$proof/bound-after"
cp "$bench/two-slides.op" "$proof/bound-after/deck.op"
```

Start the daemon in a separate terminal. Use only a disposable copy outside the checkout. The test page mounts the release CanvasKit editor on the normal file-bound transport.

```sh
bash "$bench/serve.sh" "$proof/site-after" "$proof/bound-after/deck.op" 19028
```

```sh
node "$bench/openpencil-replay.mjs" http://127.0.0.1:19028 \
  "$proof/bound-after/deck.op" "$proof/web-after" after

# Stop and restart the daemon on the saved copy, then verify the fresh process.
node "$bench/openpencil-replay.mjs" http://127.0.0.1:19028 \
  "$proof/bound-after/deck.op" "$proof/web-reopened" reopened

# Use an independently staged baseline and separate writable copy on port 19027.
node "$bench/openpencil-replay.mjs" http://127.0.0.1:19027 \
  "$proof/bound-before/deck.op" "$proof/web-before-final" before

OPENPENCIL_R27_NATIVE_OUT="$proof/native" cargo test --locked --offline \
  -p op-host-native --features gl-host --test r27_presentation
```

`openpencil-replay.mjs` uses GET requests only for before/after document receipts. It drives actual Play controls, keyboard edit and Undo, and File → Save with trusted browser input. Opening or writing a non-test file is unnecessary. `r27_presentation` paints real Skia through `WidgetHostNative`, using host pointer and keyboard handlers without an OS window.

Recompute from the local raw archive without Chrome or network access. The archive SHA-256 is `d027ee7b10a8353af49e20851a50957ffc94f2c1435fc9a6b580426bff89027c`. If the local audit is absent, capture the traces and receipts with the commands above.

```sh
unpack=$(mktemp -d "${TMPDIR:-/tmp}/op-r27-archive.XXXXXX")
tar -xzf "${OP_R27_ARCHIVE:-$bench/../../pen-dev-audit/r27-presentation/raw-evidence.tar.gz}" -C "$unpack"
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/measure.py" "$unpack/geometry.json" \
  "$unpack/pen-reference" "$unpack/web-before-final" "$unpack/web-after" "$unpack/web-reopened"
cmp "$bench/geometry.json" "$unpack/geometry.json"
PYTHONDONTWRITEBYTECODE=1 python3 "$bench/check-evidence.py" "$unpack" "$unpack/geometry.json"
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r24-drag-phase/verify-play.py "$unpack/r15-play"
```
