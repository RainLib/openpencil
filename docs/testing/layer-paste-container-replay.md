# R53 Layers Paste between free-layout frames

Run from the repository root.

## Anonymous Pen reference

```sh
r53_run="$(mktemp -d)"
python3 -u docs/testing/layer_paste_container_reference.py "$r53_run/pen"
```

Each width opens a new anonymous draft in private headless Chromium
and goes offline before edits. Only that draft's own acknowledged
clipboard writes are read. The script creates two ordinary,
unrotated frames at different document origins, two source
rectangles, two destination children and a root rectangle. It
captures local and derived world bounds, sibling ordering,
selection/focus, zoom and Undo. It repeats both target routes at
1298 × 1029 and 820 × 760 CSS px at DPR 2, including the reverse
destination. The source-deletion and tree-focused shortcut probes
are observational. No Pen lock is simulated or asserted when a
public lock control is not found.

## Mounted CanvasKit and on-disk round trip

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r53_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r53_run/pkg/assets"
python3 -u docs/testing/layer_paste_container_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/web"
```

The replay copies the checked-in synthetic fixture into separate
wide and narrow pages. At each width it invokes the real parent
menu on a child row and the frame row with pointer and Enter, and
exercises copying from root. It checks the destination and fresh
ID, frame-local and world coordinates, paint, canonical focus and
one Undo/Redo. The entire expected document must match, including
other pages and the copied source. Lock and deletion operations
use the same real menu, and a failed Paste must leave no extra
history. File → Save must be acknowledged by the loopback daemon
and on-disk bytes must contain the expected pages. A fresh daemon
and browser reopen the actual file, nudge both saved nested
rectangles, and undo each edit.

## Native and regressions

```sh
OPENPENCIL_R8_SKIA_DIR="$r53_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture --test-threads=3
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-editor-core --lib
python3 -u docs/testing/layer_menu_clipboard_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/r45"
python3 -u docs/testing/layer_paste_viewport_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/r49"
python3 -u docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/svg"
python3 -u docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/png"
python3 -u docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/html"
python3 -u docs/testing/layer_copy_json_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/json"
python3 -u docs/testing/layer_copy_tailwind_replay.py --daemon target/debug/op-host-web-server --bundle "$r53_run/pkg" --out "$r53_run/tailwind"
cargo fmt --all -- --check
bash tools/check-file-line-cap.sh
bash tools/check-widget-boundary.sh
bash tools/check-text-measure.sh
python3 tools/export-i18n-catalogs.py --check
python3 tools/check-duplication.py
python3 -m py_compile docs/testing/layer_paste_container_reference.py docs/testing/layer_paste_container_replay.py docs/testing/layer_menu_clipboard_replay.py
git diff --check
```

Pass `--tailwind-package /path/to/existing/tailwindcss` to additionally
check offline compilation of utilities. Native uses the real
Skia/widget host and includes a separate document-clipboard paste
command control. No physical desktop window or OS clipboard is used.
