# R40 Layers parent stacking and canonical row focus

From the repository root, allocate a fresh output directory. The public
reference opens one anonymous Pen page at a time in a new private
headless Chromium profile. Edits happen offline and no logged-in file is
opened. The only clipboard reads follow a confirmed write from the active
scratch page and are scoped to the browser's isolated clipboard. The raw
SVG is stored as text.

```sh
r40_run="$(mktemp -d)"
python3 -u docs/testing/layer_menu_order_reference.py "$r40_run/pen"
```

The main reference measures an ordinary rectangle at 1298 × 1029 and
820 × 760 CSS pixels, each DPR 2. It records visible parent rows and
separators, Copy as SVG through pointer and keyboard, direct parent Esc,
first child Esc, second Esc and order at both sibling boundaries. A
separate profile draws a frame and two shapes to measure nested siblings.

## CanvasKit and historical regression replays

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r40_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r40_run/pkg/assets"

python3 -u docs/testing/layer_menu_order_replay.py --daemon target/debug/op-host-web-server --bundle "$r40_run/pkg" --out "$r40_run/web"
python3 -u docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r40_run/pkg" --out "$r40_run/svg"
python3 -u docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r40_run/pkg" --out "$r40_run/png"
python3 -u docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r40_run/pkg" --out "$r40_run/html"
python3 -u docs/testing/layer_copy_json_replay.py --daemon target/debug/op-host-web-server --bundle "$r40_run/pkg" --out "$r40_run/json"
python3 -u docs/testing/layer_copy_tailwind_replay.py --daemon target/debug/op-host-web-server --bundle "$r40_run/pkg" --out "$r40_run/tailwind"
python3 -u docs/testing/layer_copy_feedback_replay.py --daemon target/debug/op-host-web-server --bundle "$r40_run/pkg" --out "$r40_run/copy-feedback"
node tools/replay-editor-menus.mjs "$r40_run/r8" "$r40_run/pkg"
node tools/replay-layer-tree.mjs "$r40_run/r12" "$r40_run/pkg"
```

To independently compile Tailwind utilities offline as well, append
`--tailwind-package /path/to/unpacked/tailwindcss/package` to the Tailwind
replay. A local Tailwind 4.3.3 was used here.

When the local R36 audit archive is present, compare its prior real
clipboard payloads against this run with `cmp`:

```sh
r36_audit=docs/pen-dev-audit/r36-copy-feedback
for r40_width in 1298 820
do
  cmp "$r36_audit/regression-svg/$r40_width-pointer.svg" "$r40_run/svg/$r40_width-pointer.svg"
  cmp "$r36_audit/regression-png/$r40_width-pointer-payload.png" "$r40_run/png/$r40_width-pointer-payload.png"
  cmp "$r36_audit/regression-html/$r40_width-pointer.html" "$r40_run/html/$r40_width-pointer.html"
  cmp "$r36_audit/regression-tailwind/$r40_width-pointer.html" "$r40_run/tailwind/$r40_width-pointer.html"
  cmp "$r36_audit/regression-json/$r40_width-rectangle-pointer.json" "$r40_run/json/$r40_width-rectangle-pointer.json"
done
```

The R40 replay takes a temporary copy of `layer-stack-order.op` and
mounts real CanvasKit. It compares the full canonical document and then
the paint at overlapping pixels. Bring to Front moves the one selected
row to index 0. Send to Back appends it to that same sibling list. The
other children retain order, the camera and selection stay put, and no
history item is added when the target is already at the requested edge.
The old bracket shortcuts still move one step and are not advertised as
shortcuts for these different operations. The locked and multiselection
paths keep the preexisting treatment.

## Native and repository checks

```sh
OPENPENCIL_R8_SKIA_DIR="$r40_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-i18n
cargo fmt --all -- --check
git diff --check
bash tools/check-file-line-cap.sh
bash tools/check-widget-boundary.sh
python3 tools/export-i18n-catalogs.py --check
python3 tools/check-duplication.py
python3 -m py_compile docs/testing/layer_menu_order_reference.py docs/testing/layer_menu_order_replay.py
```

Native exercises the real shared pointer, keyboard and AccessKit routes
with Skia raster witnesses. Clipboard coverage ends at the delivery
queue or injected acknowledgement, with no calls to the system clipboard
and no claim about a physical window, screen reader or OS paste.
