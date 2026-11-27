# R28 Layers Copy as HTML + CSS

The anonymous reference and product replays own separate temporary
Chromium headless profiles. Each reads only a matching write made after
an explicit click or key activation in its isolated scratch page. Chrome
headless uses its in-memory clipboard. No OS clipboard, existing profile,
user draft or account is part of the tests.

In the reference, the public editor loads at its anonymous root, verifies
that the new document is blank and then goes offline before any edits.
It records the real clipboard text, not HTML scraped from the inspector.
Do not open the reference payload as a webpage, since Pen's sample
includes remote font links.

```sh
r28_run="$(mktemp -d)"
python3 docs/testing/layer_copy_html_reference.py "$r28_run/reference"
```

For OpenPencil, the replay copies a second-page frame with an overlapping
rectangle and styled text, then a closed vector. It uses the production
CanvasKit, real local daemon and disposable fixture copy. Chromium opens
the unchanged clipboard payloads as `file:` documents with the network
offline and HTTP requests blocked. The trace checks computed CSS, pixels,
SVG closure and winding, and the lack of any subresource request.

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r28_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r28_run/pkg/assets"

python3 docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r28_run/pkg" --out "$r28_run/html"
python3 docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r28_run/pkg" --out "$r28_run/svg"
python3 docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r28_run/pkg" --out "$r28_run/png"
node tools/replay-editor-menus.mjs "$r28_run/r8" "$r28_run/pkg"
node tools/replay-layer-tree.mjs "$r28_run/r12" "$r28_run/pkg"
```

The two DPR2 editor sizes are 1298 × 1029 and 820 × 760. The replay
covers pointer, Enter, Space, semantic click, nested Esc, a 520 px left
flip, hidden and off-page content, a deliberately unsupported shape,
the real clipboard MIME, unchanged camera and selection, and one Undo
which removes only the real pre-copy nudge.

Native exercises the same Skia widgets and text delivery queue. That
test stops at the queue and does not call OS copy or paste APIs.

```sh
cargo test --offline --locked -p op-codegen
OPENPENCIL_R8_SKIA_DIR="$r28_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus
```
