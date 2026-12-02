# R36 Layers Copy as success feedback

The reference replay uses a new anonymous Pen blank in a disposable
Chromium headless profile. All edits occur offline. Only the current
page's confirmed write is read back from the in-memory clipboard.
Do not open the reference HTML payloads as web pages. They are captured
as text and some contain remote resource links.

```sh
r36_run="$(mktemp -d)"
python3 -u docs/testing/layer_copy_feedback_reference.py "$r36_run/pen"
```

The reference records at 1298 × 1029 and 820 × 760 CSS pixels, DPR 2.
It saves all five format labels, the parent and child menus, actual
write acknowledgements, DOM frames, computed styles, focus, dark and
light screenshots, and repeat-copy stack behavior. Use `--light-only`
to repeat only the actual Pen Settings → Light scenario on a fresh draft.

## CanvasKit

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r36_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r36_run/pkg/assets"

python3 -u docs/testing/layer_copy_feedback_replay.py --daemon target/debug/op-host-web-server --bundle "$r36_run/pkg" --out "$r36_run/web"
python3 -u docs/testing/layer_copy_tailwind_replay.py --daemon target/debug/op-host-web-server --bundle "$r36_run/pkg" --out "$r36_run/tailwind"
python3 -u docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r36_run/pkg" --out "$r36_run/html"
python3 -u docs/testing/layer_copy_json_replay.py --daemon target/debug/op-host-web-server --bundle "$r36_run/pkg" --out "$r36_run/json"
python3 -u docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r36_run/pkg" --out "$r36_run/png"
python3 -u docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r36_run/pkg" --out "$r36_run/svg"
node tools/replay-editor-menus.mjs "$r36_run/r8" "$r36_run/pkg"
node tools/replay-layer-tree.mjs "$r36_run/r12" "$r36_run/pkg"
cargo check --offline --locked --target wasm32-unknown-unknown -p op-host-web --no-default-features --features web
```

To also compile the copied Tailwind classes independently, append
`--tailwind-package /path/to/unpacked/tailwindcss/package` to the Tailwind
replay. This needs only an existing local Tailwind package, verified here
with 4.3.3, and does not fetch a CDN stylesheet.

Each replay opens a temporary copy of a checked-in synthetic document in
a private browser profile attached to the loopback daemon. The feedback
test holds the return of a real text write first and verifies that it
doesn't show feedback until the returned Promise resolves. Separate
negative tests reject a text write and inject a failed same-origin raster
response. They do not read any clipboard on failure. The two Esc stages
produce neither a write nor a notice. The success replays run through
the real CanvasKit paint and status tree, not a browser toast mock.

## Native Skia and adapter boundary

```sh
OPENPENCIL_R8_SKIA_DIR="$r36_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-host-desktop --bin openpencil-desktop layer_text_adapter
OPENPENCIL_R22_NATIVE_PNG="$r36_run/native-payload.png" cargo test --offline --locked -p op-host-desktop --bin openpencil-desktop selected_png_reaches
cargo check --offline --locked -p op-engine-ffi --features editor
cargo test --offline --locked -p op-editor-core --lib
cargo test --offline --locked -p op-i18n
```

The native tests route pointer and keyboard to the real menu, then feed
adapter outcomes without setting the system clipboard. They assert
Skia pixels, status geometry, timing, focus, selection, camera and
history. The desktop PNG test also runs the real selected-raster encoder
and validates the image before returning a synthetic adapter success.
Physical OS clipboard writes, assistive-technology announcements, and
VS Code relay-only writes are not verified by these tests. A relay without
an outcome doesn't produce a success notice.

## Static checks

```sh
cargo fmt --all -- --check
git diff --check
bash tools/check-file-line-cap.sh
bash tools/check-widget-boundary.sh
bash tools/check-text-measure.sh
python3 tools/export-i18n-catalogs.py --check
python3 tools/check-duplication.py
python3 -m py_compile docs/testing/layer_copy_feedback_reference.py docs/testing/layer_copy_feedback_replay.py docs/testing/layer_copy_png_replay.py
```
