# R57 Layers Paste to replace

Run the commands from the repository root. The single checked-in `.op`
fixture is synthetic. The Web replay copies it into two separately named
pages so both widths can share the same real Save and cold-reopen test.
The [captured observations](layer-paste-replace-observations.json) record
the measured Pen receipts and four CanvasKit round trips from this run.

## Anonymous Pen

```sh
r57_run=$(mktemp -d /tmp/openpencil-r57.XXXXXX)
python3 -u docs/testing/layer_paste_replace_reference.py "$r57_run/pen/wide" --width wide
python3 -u docs/testing/layer_paste_replace_reference.py "$r57_run/pen/narrow" --width narrow
```

Each run opens a fresh anonymous browser profile, starts from an empty
draft, and goes offline before drawing. At 1298 × 1029 or 820 × 760 CSS px
and DPR 2, the script invokes the real Layers menu with pointer and Enter.
It measures two independently colored rectangle pairs, one at the root
and one directly in an ordinary Frame. It checks straight, source-rotated,
target-rotated and both-rotated cases. The visible Inspector gives the
painted top-left. Explicit successful Copy actions give public scratch
node receipts for the old target, source, replacement, surviving source
and restored target. The script checks only copies it wrote in its own
headless tab. No OS clipboard, original documents or account are used.

The observed action occupies the removed target's slot and visual
top-left, but takes the copied source's size, name, fill and rotation.
The replacement is selected and the original source row takes focus.
One Undo restores the original target. The public Copy receipts expose
a distinct replacement node ID. They do not reveal Pen's internal model
or imply that OpenPencil consumes Pen's clipboard format.

## True CanvasKit and persisted edits

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r57_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r57_run/pkg/assets"
python3 -u docs/testing/layer_paste_replace_replay.py --daemon target/debug/op-host-web-server --bundle "$r57_run/pkg" --out "$r57_run/web"
```

The four browser cases require exact equality of the saved canonical
document except for the one replaced slot. They check the raster corner,
source-row focus, replacement selection, Tab to the existing eye button,
and one Undo/Redo. The command is disabled for an empty clipboard, a
locked target, parent or source, a deleted source, and a cross-group
pair. Ordinary Paste must remain available for the measured cross-group
case. The File → Save route must write the real fixture copy. A fresh
daemon/browser opens the saved file and keyboard-edits every replacement.

The supported product slice is one opaque, solid leaf rectangle replacing
another in the root or directly in the same plain top-level Frame. The
measured angles are 0° and ±90°, including equivalent whole-turn aliases.
Arbitrary rotation, containers, components, multiselection, cross-group
replacement, complex styles and system clipboard interchange are outside
this slice. No global shortcut or shortcut hint was added.

## Native Skia and regressions

```sh
OPENPENCIL_R8_SKIA_DIR="$r57_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture --test-threads=3
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-editor-core --lib
cargo test --offline --locked -p op-i18n --lib

for r57_test in layer_menu_clipboard layer_paste_viewport layer_paste_container layer_menu_order layer_copy_as layer_copy_png layer_copy_html layer_copy_json layer_copy_tailwind layer_copy_feedback
do
  python3 -u "docs/testing/${r57_test}_replay.py" --daemon target/debug/op-host-web-server --bundle "$r57_run/pkg" --out "$r57_run/$r57_test" || break
done
```

The Native test uses the actual widget host, Skia raster frames and
pointer, key and semantic actions. It does not open an OS window or
read/write the system clipboard. The earlier Paste and Copy as replays
still use their own persisted controls and isolated browser clipboard.
The Tailwind replay can also use an existing local package through
`--tailwind-package` to verify the classes with the offline compiler.
