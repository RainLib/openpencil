# In-editor Dashboard replay

This exercises W04 and W05 from the anonymous Pen reference in
`docs/pen-dev-audit/ux-rebuild-prep`. Run from the repository root. The replay
starts a real daemon on a disposable loopback origin, uses Orca's embedded
browser, and copies the synthetic `fixtures/goodies-shader-shape.op` into the
output directory. It does not touch any original document or contact Pen.

```sh
cargo build --locked -p op-host-web-server
cargo build --locked --release --target wasm32-unknown-unknown \
  -p op-host-web --no-default-features --features canvaskit
dashboard_run=$(mktemp -d /tmp/openpencil-dashboard.XXXXXX)
wasm-bindgen --target web --out-dir "$dashboard_run/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$dashboard_run/pkg/assets"
python3 docs/testing/dashboard_replay.py --daemon target/debug/op-host-web-server \
  --bundle "$dashboard_run/pkg" --out "$dashboard_run/web"
OPENPENCIL_DASHBOARD_SHOT_DIR="$dashboard_run/skia" cargo test --locked \
  -p op-host-native --features gl-host --test dashboard_capture
cargo test --locked -p op-editor-ui --lib dashboard::tests
```

Use Orca with dark appearance. The replay pins CSS viewports to 1298 × 1029
and 520 × 530 at DPR 2 and page zoom 1. Orca writes its screenshots in CSS
pixels. The anonymous origin starts with no browser-local recents, so the test
prepares the persisted preference pointing at the *same on-disk fixture* the
daemon registered at startup. The editor reads it on reload. Opening a Recent
then uses the ordinary UI and daemon action. Layout and focus probes read the
real accessibility mirror, not editor state. `--shape`, `--file-menu` and
`--save` can point at the fixture and file controls if the surrounding
workbench layout has changed.

| Evidence | Expected observation |
| --- | --- |
| `01`, `03`, `05` and `return-evidence` in `receipts.json` | The mouse opens Dashboard on the selected, dirty fixture. At rest the modal is `(99, 154.5, 1100, 720)` with the editor behind it. Esc restores the Dashboard trigger. The viewport/selection image crop and daemon document are unchanged. |
| `02-opening-motion.json`, `04-closing-motion.json`, `09b-keyboard-opening-motion.json` | Trusted pointer and key input produce bounds samples from painted frames. Scale changes around the same center and reaches its endpoint. The deterministic Rust test covers the exact 200 ms CSS `ease` opacity/scale segments. Browser scheduling and capture gaps are not animation durations. |
| `07`–`09`, `07-tab-no-motion.json` and focus receipts | Activating Recents, Drafts and Design Systems preserves the modal frame. Tab from Recents focuses Drafts without selecting it. Enter activates Drafts. The trigger is keyboard-operable and mouse close restores focus. |
| `10`–`12` | At 520 × 530 the modal is `(16, 16, 488, 498)`. Wheel scroll reveals the clipped Recent card without zooming the document. Grid and list are interactive. |
| `14`, `16`, `18` and import/picker receipts | Figma/HTML open their existing import UI, Image/SVG requests its file picker, and Local templates opens the existing catalog. |
| `19`–`26`, disk fixture and HTTP receipts | Save writes the disposable edit. Tab + Enter on New File yields a different document. The registered Recent opens the saved shape with `POST /api/file/open-recent` 200. Open local file accepts a second fixture through the real browser File/change handler. Open Studio preserves the current document. |

The Web replay intercepts the input's system-picker request so the OS chooser
does not take focus. It supplies a real browser `File` to the app's own change
handler. This does not verify the operating system file panel. The native test
drives the shared Rust host and paints to Skia, without opening the user's
desktop window or exercising a system file chooser or screen reader.
