# Goodies and Shader Fill regression

The local replay opens the real CanvasKit editor against a disk-backed daemon. It works on a copy of [the two-fill fixture](fixtures/goodies-shader-shape.op), checks the semantic dialog and keyboard focus, then adds an Iridescent Glass fill above both old fills. The replay checks a live preview pixel region, a narrow one-column scroll, one undo/redo for the addition, an Inspector edit, an acknowledged File → Save and a reopen in a new daemon process.

Run from the repository root on a machine with Orca, the wasm target and wasm-bindgen. The replay uses background Orca tabs, temporary daemon config roots and localhost ports. Both viewports use dark appearance and DPR 2. The coordinates use the R1 workspace. For the older workspace, pass `--file-menu 65 20 --save 104 191` to keep clicking the corresponding File menu and Save row.

```sh
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --no-default-features --features canvaskit
goodies_run=$(mktemp -d)
wasm-bindgen --target web --out-dir "$goodies_run/pkg" \
  target/wasm32-unknown-unknown/debug/op_host_web.wasm
bash tools/stage-web-assets.sh "$goodies_run/pkg/assets"
python3 docs/testing/goodies_asset_center_replay.py \
  --daemon target/debug/op-host-web-server --bundle "$goodies_run/pkg" \
  --out "$goodies_run/evidence" --uniform 1150 741
```

The replay writes numbered CSS-size PNGs, the saved test document and `receipts.json`. It does not connect to Pen, run a Script, import an external shader or write back to the fixture.

The shared tests pin desktop bounds, CSS ease samples, modal key ownership, narrow hit clipping and append history. The Skia raster test samples the same runtime effect without using a desktop window.

```sh
cargo test --locked -p op-editor-ui --lib
cargo test --locked -p op-host-native --features gl-host --test asset_center_touch_capture
cargo test --locked -p op-host-native --features gl-host --lib scene_template
cargo test --locked -p op-host-web --no-default-features --features canvaskit --lib scene_template
```
