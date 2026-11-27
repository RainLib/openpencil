# R33 Layers Copy as HTML + Tailwind

Right-click one supported layer in Layers, open **Copy as**, and choose
**Copy as HTML + Tailwind**. The editor writes a complete HTML document to
`text/plain`. Paste it into an `.html` file and open it directly. The
selected subtree uses Tailwind class names, with only the matching static
rules embedded in the document for offline viewing. There is no browser
Tailwind runtime, CDN, script or font download.

To reuse the body in a Tailwind project, put its markup in the project's
scanned source and let that project build the utilities. The optional
compiler check exercises this route separately from the original offline
clipboard output. The export is resolved, static geometry, not an authored
responsive layout, React component, token theme, or prototype. It shares
the HTML + CSS selection support: ordinary solid boxes, supported text and
closed vectors. The supported subset excludes effects such as shaders and
asset-dependent layers. It uses available local font families and can fall
back to system fonts.

## Reference

The replay opens a fresh anonymous Pen blank in a disposable headless
profile and goes offline before editing. It reads only a confirmed
clipboard write made by its own pointer or keyboard action. The
reference payloads are kept as raw `.txt` and inspected as text.
They contain remote dependencies and are not opened as HTML.

```sh
r33_run="$(mktemp -d)"
python3 docs/testing/layer_copy_tailwind_reference.py "$r33_run/pen"
```

## Product replay

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r33_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r33_run/pkg/assets"

python3 docs/testing/layer_copy_tailwind_replay.py --daemon target/debug/op-host-web-server --bundle "$r33_run/pkg" --out "$r33_run/web"
python3 docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r33_run/pkg" --out "$r33_run/html"
python3 docs/testing/layer_copy_json_replay.py --daemon target/debug/op-host-web-server --bundle "$r33_run/pkg" --out "$r33_run/json"
python3 docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r33_run/pkg" --out "$r33_run/png"
python3 docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r33_run/pkg" --out "$r33_run/svg"
node tools/replay-editor-menus.mjs "$r33_run/r8" "$r33_run/pkg"
node tools/replay-layer-tree.mjs "$r33_run/r12" "$r33_run/pkg"

cargo test --offline --locked -p op-codegen
cargo test --offline --locked -p op-editor-core --lib clipboard::layer_json
OPENPENCIL_R8_SKIA_DIR="$r33_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
```

Add `--tailwind-package /path/to/local/tailwindcss` to the product replay
to compile the actual HTML's classes with a locally available Tailwind
v4 package. Tested with v4.3.3. This uses the package as-is and does not
install or fetch a dependency. The replay opens the unmodified original
and separately opens a copy with only the utility stylesheet replaced
by compiler output. Both run offline with HTTP(S) blocked. Dimensions,
computed style, text, closed path winding and sampled paint must agree.

The two editor sizes are 1298 × 1029 and 820 × 760 CSS px, DPR 2. Screenshots
are normalized to CSS pixels. The replay also checks a 520 px left flip,
both levels of Esc, focus restoration, pointer, Enter, Space and semantic
activation, exact clipboard MIME, unchanged camera and selection, and a
single Undo that removes only the deliberate pre-copy nudge. Native
exercises Skia and the actual host text queue without touching the OS
clipboard. The right-press tests protect both clean and stale painted
scene caches, and a separate activation test rejects a layer hidden
after the menu is already open.
