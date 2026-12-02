# R31 Layers Copy as JSON

In Layers, right-click one layer and choose **Copy as → Copy as JSON**.
The same popup supports arrow keys, Enter, Space and the semantic menu
action. There is no new editor shortcut. The action writes plain text and
does not change the document, selection, camera or Undo history.

The payload is one static projection of the selected canonical node. It
keeps authored coordinates, ordinary geometry and style, text content,
and the selected container's visible descendants in authored order. It
does not include other pages or siblings, resolve component references
or dynamic values, or include asset sources, link targets, code, bindings
or host configuration. Literal displayed text is preserved as authored,
including URLs written as text. There is no document envelope or import
contract.

The anonymous Pen comparison opens a new blank draft in a disposable
Chromium headless profile, checks that it is signed out and goes offline
before drawing. It uses the browser's in-memory clipboard. The replay
reads only its own confirmed write after activating the real UI. It
records both a nested rectangle and a frame containing the rectangle
and a caption. It does not use the system clipboard or an existing draft.

```sh
r31_run="$(mktemp -d)"
python3 docs/testing/layer_copy_json_reference.py "$r31_run/pen"

cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r31_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r31_run/pkg/assets"

python3 docs/testing/layer_copy_json_replay.py --daemon target/debug/op-host-web-server --bundle "$r31_run/pkg" --out "$r31_run/web"
python3 docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r31_run/pkg" --out "$r31_run/html"
python3 docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r31_run/pkg" --out "$r31_run/png"
python3 docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r31_run/pkg" --out "$r31_run/svg"
node tools/replay-editor-menus.mjs "$r31_run/r8" "$r31_run/pkg"
node tools/replay-layer-tree.mjs "$r31_run/r12" "$r31_run/pkg"

cargo test --offline --locked -p op-editor-core --lib clipboard::layer_json
OPENPENCIL_R8_SKIA_DIR="$r31_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus
```

The product replay uses the real loopback daemon with a fresh copy of a
checked-in fixture. It reads and parses `text/plain` after trusted pointer
or keyboard activation or the mirrored semantic action. At 1298 × 1029
and 820 × 760 CSS pixels, DPR 2, it saves each original clipboard text,
parsed JSON receipts, screenshots and open/close frame traces. It also
checks two levels of Esc, the 520 px left flip, disabled multi-selection,
modal precedence, the absence of a new global shortcut, and a single
Undo that removes only the pre-copy nudge. Native exercises the actual
Skia widget and host queues, not a physical OS clipboard or screen reader.

The Pen sample uses literal `fill` colors, `clip` and plain text `content`.
OpenPencil uses canonical fill arrays, `clipContent` and can use styled
text runs. Matching the menu action and coordinate scope does not imply
that either product can import or paste the other's result. This feature
does not add HTML + Tailwind or change another export entry point.
