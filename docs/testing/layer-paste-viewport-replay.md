# R49 Layers Paste placement replay

Run from the repository root. Copy and Paste in this replay always mean
the ordinary Layers parent menu commands.

## Anonymous reference

```sh
r49_run="$(mktemp -d)"
python3 -u docs/testing/layer_paste_viewport_reference.py "$r49_run/pen"
python3 -u docs/testing/layer_paste_viewport_reference.py "$r49_run/pen-rectangle" --case root-wide --rectangle-source
```

Every case opens a new anonymous Pen editor with a process-local headless
clipboard. It goes offline before edits. A fresh on-canvas rectangle
and the Inspector's authored coordinates independently calibrate the
camera before Paste so an automatic zoom after Paste can't contaminate
the centre comparison. The trace records the click, actual target
bounds, viewport and chrome, source bounds, new node position, focus and
zoom. The root cases assert in-place results for ordinary visible
intersections and compare fully clipped shapes against the measured
centre candidate. Tiny compound corner clips are separate observations
and do not define a product threshold.
Separate targets at the same camera and independent pan/zoom steps
reject placement based on the right-click or target row. Nested samples
are observational because they do not follow the same root rule.

## CanvasKit, on-disk Save, and cold reopen

```sh
cargo build --offline --locked -p op-host-web-server
cargo build --offline --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir "$r49_run/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$r49_run/pkg/assets"
python3 -u docs/testing/layer_paste_viewport_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/web"
```

The replay builds a throwaway three-page file from the checked-in R45
fixture. Real browser gestures pan, independently calibrate, and open
Copy/Paste. The wide source is above the window and the narrow source is
first partly visible, then fully under the Inspector. The replay checks
the painted clone and untouched payload fields, independent row focus
and selection, and one Undo/Redo. Attempts into a locked target or
parent or after source deletion must produce no mutation or extra
history. File → Save writes the two relocated clones via a loopback
daemon and returns an HTTP receipt. A new process and profile reopen
the saved file, move both persisted clones and undo those real edits.
Ordinary Copy/Paste must make no calls to the browser clipboard.

## Regression runs

```sh
python3 -u docs/testing/layer_menu_clipboard_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/r45"
python3 -u docs/testing/layer_menu_order_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/r40"
python3 -u docs/testing/layer_copy_feedback_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/feedback"
python3 -u docs/testing/layer_copy_as_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/svg"
python3 -u docs/testing/layer_copy_png_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/png"
python3 -u docs/testing/layer_copy_html_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/html"
python3 -u docs/testing/layer_copy_json_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/json"
python3 -u docs/testing/layer_copy_tailwind_replay.py --daemon target/debug/op-host-web-server --bundle "$r49_run/pkg" --out "$r49_run/tailwind"
OPENPENCIL_R8_SKIA_DIR="$r49_run/skia" cargo test --offline --locked -p op-host-native --features gl-host --test editor_menus -- --nocapture
cargo test --offline --locked -p op-host-native --features gl-host --lib layer_right_press_
cargo test --offline --locked -p op-editor-core --lib
cargo fmt --all -- --check
bash tools/check-file-line-cap.sh
bash tools/check-widget-boundary.sh
bash tools/check-text-measure.sh
python3 tools/export-i18n-catalogs.py --check
python3 tools/check-duplication.py
python3 -m py_compile docs/testing/layer_paste_viewport_reference.py docs/testing/layer_paste_viewport_replay.py
git diff --check
```

Use `--tailwind-package /path/to/existing/tailwindcss` if offline
compilation of the generated utilities is also available. Native is the
actual shared Skia widget host and input dispatch tested at DPR 2, not
a physical OS window or clipboard.
