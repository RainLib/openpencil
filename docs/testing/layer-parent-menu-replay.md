# R61 Layers parent menu

Run from the repository root. These replays use synthetic rectangles and
Frames. No profile or clipboard from the user's browser is reused.
The [observations](layer-parent-menu-observations.json) pair the live
reference and product geometry from the two widths.

## Anonymous Pen reference

```sh
r61_run=$(mktemp -d /tmp/openpencil-r61.XXXXXX)
for r61_width in wide narrow; do
  python3 -u docs/testing/layer_parent_menu_reference.py "$r61_run/pen/$r61_width" --width "$r61_width"
  python3 -u docs/testing/layer_parent_menu_reference.py "$r61_run/pen-actions/$r61_width" --width "$r61_width" --actions-only
done
```

Each run creates a new anonymous draft and goes offline before editing.
The primary trace includes CSS geometry, borders, row style, separators,
trusted pointer/key inputs, focus, CSS/WAAPI transition samples, root and
nested Shift-click groups, actual content scrolling, and both disclosure
paths. The action trace uses explicit copies written by the scratch tab
to compare real rectangle and Frame mirrors, Frame selection, generated
flex layout and single-step Undo. It reads only its own acknowledged
writes in isolated headless Chromium.

## Mounted CanvasKit

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r61_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r61_run/pkg/assets"
python3 -u docs/testing/layer_parent_menu_replay.py --daemon target/debug/op-host-web-server --bundle "$r61_run/pkg" --out "$r61_run/web"
```

The product script uses the existing synthetic
[`layer-paste-replace.op`](fixtures/layer-paste-replace.op) plus locally
generated scroll rulers. At 1298 × 1029 and 820 × 760 CSS px at DPR 2,
it verifies the actual row and separator rectangles, cursor and collision
anchors, rendered dark highlight pixels, two-level disclosure navigation,
real Stage mirror pixels and history, the existing four layer operations,
root Shift-click grouping, and that the shown Copy key runs the same
document clipboard path as the menu. It leaves the synthetic document
unmodified after Undo and makes no system clipboard calls.

## Native and retained paths

```sh
OPENPENCIL_R8_SKIA_DIR="$r61_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture --test-threads=3
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-editor-core -p op-i18n --lib
cargo test --offline --locked -p op-host-web --no-default-features --features canvaskit --lib layer_context
for r61_case in paste_replace paste_container paste_viewport menu_clipboard menu_order copy_as copy_png copy_html copy_json copy_tailwind copy_feedback; do
  python3 -u "docs/testing/layer_${r61_case}_replay.py" --daemon target/debug/op-host-web-server --bundle "$r61_run/pkg" --out "$r61_run/$r61_case" || break
done
cargo fmt --all -- --check
bash tools/check-file-line-cap.sh
bash tools/check-widget-boundary.sh
bash tools/check-text-measure.sh
python3 tools/export-i18n-catalogs.py --check
python3 tools/check-duplication.py
git diff --check
```

The Native harness exercises the actual Skia widget host and semantic
action route with both widths and English/Simplified Chinese menu labels.
It also samples the unmodified legacy canvas context route. It does not
open a physical desktop window or use the native OS clipboard.

The three prior Paste replays and R57 replacement keep their original
document and Save/cold-open assertions. To compare Copy as bytes from
the current run against R57, use `cmp` on the five pointer receipts at
both widths. The known filenames are `*-pointer.svg`,
`*-pointer-payload.png`, `*-pointer.html` in each of the HTML and Tailwind
runs, and `*-rectangle-pointer.json`.
