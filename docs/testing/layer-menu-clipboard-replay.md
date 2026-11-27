# R45 ordinary Copy and Paste in Layers

Run from the repository root. The reference creates a fresh anonymous
Pen draft for each case, detaches the network before drawing, and reads
only the confirmed writes made in that headless browser. The synthetic
normal rich clipboard can be inspected as text without opening or
executing the captured HTML.

```sh
r45_run="$(mktemp -d)"
python3 -u docs/testing/layer_menu_clipboard_reference.py "$r45_run/pen"
python3 -u docs/testing/layer_menu_clipboard_reference.py "$r45_run/pen-rect-narrow" --case root-narrow --rectangle-source
```

The four default cases cover ordinary root and nested shapes at 1298 ×
1029 and 820 × 760 CSS pixels, DPR 2. Copy and Paste alternate pointer and
keyboard. A repeat paste to the same target distinguishes putting a new
node at the front of its sibling group from inserting next to that target.
The extra narrow root case uses a rectangle whose bounds are still in view.
Each case writes `reference.json` with the focused and selected rows as
separate fields, menu and pointer/key samples, and the confirmed MIME
receipts. Normal copy emits rich node data, not the export's SVG text.

## Mounted CanvasKit

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r45_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r45_run/pkg/assets"

python3 -u docs/testing/layer_menu_clipboard_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/web"
python3 -u docs/testing/layer_menu_order_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/order"
python3 -u docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/svg"
python3 -u docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/png"
python3 -u docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/html"
python3 -u docs/testing/layer_copy_json_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/json"
python3 -u docs/testing/layer_copy_tailwind_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/tailwind"
python3 -u docs/testing/layer_copy_feedback_replay.py --daemon target/debug/op-host-web-server --bundle "$r45_run/pkg" --out "$r45_run/feedback"
node tools/replay-editor-menus.mjs "$r45_run/r8" "$r45_run/pkg"
node tools/replay-layer-tree.mjs "$r45_run/r12" "$r45_run/pkg"
```

To also compile the copied Tailwind utilities offline, pass
`--tailwind-package /path/to/existing/tailwindcss` to its replay.

The replay copies the checked-in two-page synthetic document to the run
directory and starts a real loopback daemon. Normal Copy and Paste must
make zero calls to the browser clipboard. A separately trusted Copy as
SVG verifies that the format receipt is independent of the saved document
clipboard. Paste creates just one node at the front of its current sibling
list with a fresh ID and the same authored geometry, then focuses the
clicked target while selecting the new node. Undo/Redo and a second paste
prove history and one-shot dispatch. The replay selects File → Save,
checks the successful loopback save and the written `.op`, then restarts
the daemon and browser and moves each of the two saved clones using an
actual arrow key. The new process has no pending ordinary clipboard.

Menu Paste is available for a single rectangle/ellipse source whose
original row and target rectangle/ellipse still share a sibling group in
the active document. It does not import external clipboard content or
inspect the system clipboard. Current shortcuts retain their existing
placement and platform behavior. Copy as has its own format/output path.
Cross-parent/menu-container placement, offscreen repositioning, Pen rich
clipboard interchange, and Paste to replace are outside the slice.

## Native and repository checks

```sh
OPENPENCIL_R8_SKIA_DIR="$r45_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-editor-core --lib
cargo fmt --all -- --check
git diff --check
bash tools/check-file-line-cap.sh
bash tools/check-widget-boundary.sh
bash tools/check-text-measure.sh
python3 tools/export-i18n-catalogs.py --check
python3 tools/check-duplication.py
python3 -m py_compile docs/testing/layer_menu_clipboard_reference.py docs/testing/layer_menu_clipboard_replay.py
```

The native test uses the actual widget host and Skia at both DPR 2
viewports. It does not open a physical native window, call the desktop
pasteboard, or claim to test OS paste and assistive technology.
