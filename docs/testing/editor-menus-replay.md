# Professional editor menus (R10)

R10 covers Zoom (O05) and File (W03). Compare with the Pen observations under `docs/pen-dev-audit/ux-rebuild-prep/`. Use the repo's disposable fixtures only.

| Check | Expected |
| --- | --- |
| Zoom at 1298 × 1029 CSS px, dark, DPR 2 | The status pill anchors the 188 × 236 panel at (1102, 749) without an Inspector. With a real selection, the panel follows the status pill to the left of the Inspector. Opening and Escape leave the camera unchanged. |
| Zoom motion | 150 ms, CSS `ease`. The panel scales from .95 to 1 at its bottom center and fades in. Its bottom moves up by 8 px on entry. Exit fades and scales without moving the bottom back down. Reduced motion uses the resting pose immediately. |
| Zoom commands | Click 100%. Use arrows and Enter for Fit and Selection. Selection is disabled without selected art. Escape returns to the editor, selection survives a camera action, and the arrow key nudges the real node after dismissal. |
| File | At both tested widths, (13, 49, 208, 222) on Web, with scrollable local actions and no interpolated panel poses. The menu gets focus on open. Escape returns it to the trigger. Enter reopens, and arrows expose the actual active item. |
| File round trip | Edit the disposable square at x58, save at x59, require a File Save HTTP 200 and read the bytes from disk. New installs the starter scene. Open the saved file in the real Chrome chooser. Save As verifies the reopened scene's x59, two pages and slides metadata from the downloaded file. |

## Run

```sh
replay_dir="$(mktemp -d)"
mkdir -p "$replay_dir/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked --release --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$replay_dir/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$replay_dir/pkg/assets"

python3 docs/testing/editor_menus_replay.py --headless --daemon "$PWD/target/debug/op-host-web-server" \
  --bundle "$replay_dir/pkg" --out "$replay_dir/menus"
python3 docs/testing/goodies_asset_center_replay.py --daemon "$PWD/target/debug/op-host-web-server" \
  --bundle "$replay_dir/pkg" --out "$replay_dir/goodies" --uniform 1150 675
python3 docs/testing/dashboard_replay.py --daemon "$PWD/target/debug/op-host-web-server" \
  --bundle "$replay_dir/pkg" --out "$replay_dir/dashboard"

OPENPENCIL_EDITOR_MENU_SHOT_DIR="$replay_dir/skia" cargo test --locked -p op-host-native \
  --features gl-host --test editor_menus_capture --test editor_navigation_capture --test dashboard_capture
```

The menu run uses a private Chrome profile (Node 22+ and local Chrome, or set `OPENPENCIL_CHROME_BIN`). It records trusted input, DPR, time-stamped menu bounds and focus, actual CanvasKit transition images, and the browser download from the reopened state. Run without `--headless` for the Orca embed. A backgrounded tab may not render intermediate frames on time. Orca intercepts the disposable File input and Save As Blob to avoid opening a system picker or writing to the system Downloads directory.

The existing [R1 workspace replay](editor-workspace-r1/README.md) also verifies editable SVG import, slides, focus, and file save/open. R1, Dashboard and Goodies read current File hit coordinates from the accessibility mirror. Their historical bundle fallback remains available. R2's pre-Inspector bundle used `--uniform 1150 741 --file-menu 65 20 --save 104 191`. Both versions assert shader parameters, history, save acknowledgment, disk content, and independent reopen.

The Skia test drives the native host and writes offscreen raster frames. It does not drive the macOS window or OS picker. Local Open in Web is intentionally unbound from the daemon's save path, so the round-trip check reads the actual browser Save As file rather than treating an unrelated daemon snapshot as the reopened browser model.
