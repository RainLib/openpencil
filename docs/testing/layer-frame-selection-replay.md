# Layers Frame selection (R65)

This covers the professional Layers parent menu, not the legacy Canvas menu.
The command creates a fixed, transparent, free-layout Frame in the selected
sibling span. Each original rectangle keeps its ID, paint order, style and
world position. The new Frame is selected, initially collapsed, and receives
row focus when the menu closes. Its children keep their existing row IDs and
gain one semantic level when revealed. One Undo restores the original
selection and document. Redo restores the same Frame and child IDs.

The enabled slice is a contiguous selection of plain, fixed-size, opaque
solid rectangles at the page root or directly inside a fixed, untransformed,
free-layout root Frame. Nested members must be explicitly positioned and
their bounds must fit within the existing Frame. Fractional Frame origins
are preserved. Relative offsets that would be rounded in the new hierarchy
are excluded so wrapping does not visibly relocate the rectangles.
A locked leaf or parent, hidden or collapsed ancestor, mixed parent, gap in
the selected sibling span, rotation, complex styling, bindings, or layout
dependency disables the operation. Activation checks current state again.
No Flex, extra global shortcut, collaborator mutation, or Canvas action was
added.

## Anonymous reference

Run from the repository root. The replays use fresh headless Chromium
processes and synthetic scratch documents. The Pen replay goes offline
before edits and reads only its own acknowledged synthetic Copy receipts.

```sh
r65_run=$(mktemp -d /tmp/openpencil-r65.XXXXXX)
for r65_width in wide narrow; do
  python3 -u docs/testing/layer_frame_selection_reference.py "$r65_run/pen/$r65_width" --width "$r65_width"
done
```

Both dark viewports (1298 × 1029 and 820 × 760 CSS, DPR 2) showed
**Frame selection ⌘⌥G** directly after Group selection and before Flex. The
28 CSS px row started at x205 on the x201 parent menu. Its y followed the
click and the available vertical space. The pointer and arrow/Enter routes
both produced a real Frame with folded children. One Undo restored the
document, but the observed Pen selection was then empty. Pen focus after
activation was the body in root cases and a different tree row in the nested
sample. OpenPencil intentionally makes the new selected row usable by
keyboard and does not bind the displayed Pen shortcut.

| Pen selection | New Frame x, y, w, h | Children in Pen receipt |
| --- | --- | --- |
| One root rectangle | −155, −250, 53, 59 | Target (0, 0) |
| Two adjacent roots in either click order | −188, −334, 86, 143 | Source (0, 0), Target (33, 84) |
| Two adjacent children inside a plain Frame | 18, 31, 103, 126 | Source (0, 0), Target (49, 73) |

The nested x/y values are relative to the existing parent. Pen's receipt
lists the sampled two children back-to-front. OpenPencil keeps its own
unchanged front-first storage and tree order. The Pen rotated rectangle had
different projected bounds and remains outside this implementation. The
attempted Pen nonadjacent and mixed Frame/rectangle selections did not
acquire the intended cohort, so they did not establish a reference action
or enablement rule.

## CanvasKit and real file round trip

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r65_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r65_run/pkg/assets"
python3 -u docs/testing/layer_frame_selection_replay.py --daemon target/debug/op-host-web-server --bundle "$r65_run/pkg" --out "$r65_run/web"
```

The [fixture](fixtures/layer-frame-selection.op) includes both rectangle
cohorts, surrounding siblings, a clipped existing Frame, a naming collision,
and a rotated negative. The replay makes two editable pages, uses actual
right click, Shift-click, arrow/Enter, and the semantic menu action, and
records menu and row focus. For each action it compares the complete daemon
document, equivalent painted swatch bounds without selection overlays,
camera/zoom, collapse state, tree levels and IDs, and Undo/Redo. It also
uses File > Save, opens the saved OP document in a new daemon and browser
profile, then selects, nudges and undoes a child in each saved Frame.

## Skia and retained behavior

```sh
OPENPENCIL_R8_SKIA_DIR="$r65_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture --test-threads=3
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-editor-core -p op-i18n --lib
for r65_case in parent_menu menu_order menu_clipboard paste_viewport paste_container paste_replace copy_as copy_png copy_html copy_json copy_tailwind copy_feedback; do
  python3 -u "docs/testing/layer_${r65_case}_replay.py" --daemon target/debug/op-host-web-server --bundle "$r65_run/pkg" --out "$r65_run/regressions/$r65_case" || break
done
```

The Native harness exercises actual Skia raster output and shared host
mouse, key and accessibility dispatch, including the unchanged Canvas
context route. It does not exercise a physical system window, screen reader,
or OS clipboard. The old menu and clipboard replays remain separate,
including Copy as payloads and Paste/Replace Save and reopen assertions.
