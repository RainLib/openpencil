# R22 Copy as PNG replay

The test fixture is a 96 × 64 gray ellipse over a larger, opaque red
sibling. Copying the ellipse should write a tight 192 × 128 `image/png`
with transparent corners, a gray center and no red sibling pixels. This
uses the selected-node raster exporter, independently of the File export
format and scale. The command is only in the Layers-row submenu and does
not register a global shortcut.

Run the Web test from the worktree with a local Chromium 158 (or set
`OPENPENCIL_CHROME_BIN` to that binary), Rust's wasm32 target and the
workspace-pinned wasm-bindgen. The replay creates its own managed daemon,
fixture copy and temporary headless profile. It reads back only a confirmed
write from the isolated browser and exact scratch origin. Do not point a
clipboard replay at an existing browser profile or system clipboard.

```sh
r22_run="$(mktemp -d)"
cargo build --locked --offline -p op-host-web-server
cargo build --locked --offline -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r22_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r22_run/pkg/assets"

python3 docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r22_run/pkg" --out "$r22_run/png"
python3 docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r22_run/pkg" --out "$r22_run/svg"
node tools/replay-editor-menus.mjs "$r22_run/r8" "$r22_run/pkg"
node tools/replay-layer-tree.mjs "$r22_run/r12" "$r22_run/pkg"
```

For the reference, the public editor opens anonymously at its root and the
probe verifies a blank new scratch before drawing. It switches the page
offline before exercising the controls. No account, upload or existing
document is used. Run at both DPRs to distinguish fixed 2× output from
screen scaling.

```sh
python3 docs/testing/layer_copy_png_reference.py "$r22_run/pen-dpr2"
python3 docs/testing/layer_copy_png_reference.py "$r22_run/pen-dpr1" --dpr 1
```

The Web receipt covers pointer, keyboard and semantic click on the PNG row
at 1298 × 1029 and 820 × 760, a 520 px left flip, focus restoration, actual
PNG bytes, same-origin request traces, unchanged editor selection/painted
camera and one Undo that removes the pre-copy nudge. The SVG replay handles
either the one-row or two-row submenu and retains its original SVG assertions.

Native tests use the real shared host input/Skia and the actual encoded PNG
at the macOS adapter boundary, with an injected sink. They do not write or
read the system pasteboard. Linux, Windows and embedded or online Web are
not enabled by this change.

```sh
OPENPENCIL_R8_SKIA_DIR="$r22_run/skia" cargo test --locked --offline -p op-host-native --features gl-host --test editor_menus
OPENPENCIL_R22_NATIVE_PNG="$r22_run/native-clipboard.png" cargo test --locked --offline -p op-host-desktop --bin openpencil-desktop selected_png_reaches_the_native_adapter_as_bytes_with_no_sibling
cargo test --locked --offline -p op-host-web --features canvaskit layer_png
```
