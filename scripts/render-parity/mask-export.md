# Mask and export parity

[Open the editable fixture](../../crates/op-render-export/tests/fixtures/pen-dev-mask-export.op), derived from `pen-dev-shader-effects.op`. It uses hard-colour probes in place of text and gradients so the masks and backdrop scopes can be tested independently of font selection. The document is 384 × 240. The top-level masks are to the left of a mirrored 13° container with nested masks and 60% opacity. An editable SVG path on the board moves 144 document pixels at mount and is visible through a backdrop shader.

## Coverage and paint order

- Alpha uses the rendered source's alpha. Luminance uses rendered RGB brightness multiplied by alpha. This includes the source's children, clip, authored opacity and supported effects. It excludes the run's colour and editor chrome.
- Vector uses opaque geometric coverage of visible authored fill **and** stroke, not the paint's nonzero opacity, texture pixels or effects. A centred SVG stroke extends the mask on both sides and a stroke-only open path leaves its interior empty. SVG even-odd holes remain empty wherever the stroke does not cover them. Supported sources are leaf rectangles/frames with corners, ovals/arcs/rings, regular polygons, lines with an authored stroke, SVG paths, and anchor paths with a closed fill or authored stroke. This follows each shape's existing rendered stroke geometry rather than adding new stroke alignment, dashes or joins. Fully transparent sources yield no coverage. Groups, containers with children, glyphs and widgets have no Vector silhouette here and yield an empty masked run rather than showing unmasked content. Use Alpha or Luminance for a rendered subtree.
- Front siblings are scoped to their nearest preceding mask in paint order. Effects inside the run execute before the mask cuts the resulting pixels. A backdrop reader in that run can read preceding siblings in the same run, not the page or the enclosing group fill below it. The compatible surface replays ancestor shape clips so a shader cannot bring clipped-out sibling pixels back into view. The mask source is a separate pass. An enclosing opacity layer applies once, after the run is masked.
- Export the board to keep backdrop inputs painted by its children and fill. Its own child masks still apply. Exporting only the glass is an isolated subtree export without external siblings or the board fill. The whole page includes the top-level mask runs outside the board. The still exports use the authored state at 0 ms.
- SVG retains ordinary paths as vector markup. The serializer diagnoses texture fills, effect stacks and sibling masks that it cannot preserve and suggests PNG. Exporting the mask shape *by itself* does not reproduce the sibling operation.

## Reproduce the receipts

Run `cargo test --locked -p op-render-export --lib mask_export` for native raster probes at 1× and 2×. The tests cover paint and crop behavior and do not exercise desktop panel interaction.

Build the browser editor with `cargo build --locked --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit`. With a matching `wasm-bindgen` CLI, generate the package in the receipt site's `pkg` directory:

```sh
proof_dir="$PWD/target/fx05-fx06-receipts"
mkdir -p "$proof_dir/site/pkg"
wasm-bindgen --target web --out-dir "$proof_dir/site/pkg" target/wasm32-unknown-unknown/debug/op_host_web.wasm
bash tools/stage-web-assets.sh "$proof_dir/site/pkg/assets"
cp -R crates/op-host-web/assets/canvaskit "$proof_dir/site/canvaskit"
cp crates/op-render-export/tests/fixtures/pen-dev-mask-export.op "$proof_dir/source.op"
```

Build the desktop host with `cargo build --locked -p op-host-desktop`. Start its local daemon with the fixture copy and an isolated profile:

```sh
OPENPENCIL_DEV_PROFILE_DIR="$proof_dir/native-profile" \
  OPENPENCIL_DEV_INSTANCE_PORT=18764 \
  target/debug/openpencil-desktop --serve-web 18763 "$proof_dir/source.op" --host 127.0.0.1
```

In a second shell, run the test server and open `http://127.0.0.1:18762/` in a WebGL-capable browser:

```sh
python3 scripts/render-parity/mask-export-proof.py --output "$proof_dir" serve --site "$proof_dir/site"
```

1. Wait for `html[data-fx=ready]` and call `await fx.evidence()` in the browser console. Check `gpu: true` and the 21 expected interior colours within two channel values. Zoom to 200%, centre the board again, and call `await fx.evidence("zoom")`.
2. Before each export, use `fx.captureNext("<name>")` to save the real download to the receipt directory. Use File → Export with no selection for `web-page-t0.png`, the selected board for `web-board-t0.png`, and only **Backdrop (board vs isolated selection)** for `web-glass-t0.png`. Choose PNG at 1×. Export the **Editable vector moving on mount** selection as SVG to `web-vector.svg`. The script only intercepts those product download blobs, not the renderer.
3. Use File → Export → MP4, with Mask Export Board, Mount, 1.00 s, 12 fps and 1×. Capture `web-mount.mp4`. The browser uses the shipping local CanvasKit **raster** encoder input, separate from the WebGL display. The test server proxies PNG requests to the daemon but does not serve an MP4 API. `fx.motionRequests` should stay empty. The harness also retains the first CanvasKit frame before H.264 encoding.
4. Collect the daemon's explicit requests for the same scope/options and compare both original artifacts with FFmpeg and ffprobe.

```sh
python3 scripts/render-parity/mask-export-proof.py --output "$proof_dir" export
python3 scripts/render-parity/mask-export-proof.py --output "$proof_dir" compare
python3 scripts/render-parity/mask-export-proof.py --output "$proof_dir" stills
```

`motion-frame-comparison.json` compares decoded RGB at every presentation timestamp. The clip's first and last frames must differ. `still-comparison.json` distinguishes the GPU display (sampled at document-pixel centres), the browser MP4's unencoded CanvasKit input, and the product PNG downloaded from the daemon. Equal scope, dimensions, and timestamps do not imply exact pixel equality across Skia builds.
