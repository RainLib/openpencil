# R35 · File SVG Layer Blur

## Anonymous Pen reference

In a fresh isolated anonymous profile, open a blank Pen workspace, then take
the browser offline before editing. Create a 540×390 clipped frame with one
closed Pen-tool path and a separate 195×120 solid rectangle at (314, 125).
The two positive measurements and the zero use the same unrotated rectangle.
Open the Layer Blur row again after committing a value to confirm persistence.
Export the frame as SVG through Inspector **Export layer**, never Copy as SVG.

| Inspector Blur | Exported σ | Filter region (x, y, width, height) | Rectangle placement |
| --- | --- | --- | --- |
| 0 | No filter | — | `translate(314 125)` |
| 6 | 3 | (−9, −9, 213, 138) | `translate(314 125)` |
| 15.5 | 7.75 | (−23.25, −23.25, 241.5, 166.5) | `translate(314 125)` |
| 12, Inspector angle 27° | 6 | (−18, −18, 231, 156) | `matrix(0.891007 -0.45399 0.45399 0.891007 297.3874 175.8037)` |

The positive cases use `filterUnits="userSpaceOnUse"`, `sRGB` interpolation
and the default user-space primitive units. The object remains a rectangle,
the second object remains a plain path, and no bitmap is embedded. Exporting
only the rotated rectangle gave a 276.645×243.8688 viewport, matching the
transformed filter rectangle rather than the unfiltered body. The measured
formula is σ = Inspector value / 2 and an outset of 3σ on each side.

## Supported File/Inspector subset

One positive ordinary Layer Blur on a solid, unstroked rectangle leaf becomes
`feGaussianBlur` in the shared File SVG writer. Use the existing scene's
absolute layout coordinates for the filter region rather than adding an extra
translation to the object. The original node and ancestor transforms still
apply to the filter, and the existing frame/ancestor clip wraps its output.
Bounds include the halo before composing the viewBox. A zero is not a filter.
The node remains vector at any SVG display size. The same file can have an
ordinary vector sibling or a separate permitted R30 PNG patch at its normal
stack position. A blur does not rasterize the scene or ask the renderer to
make an image.

Combined effects, non-solid or stroked blur sources, image-filled or container
blur sources, non-source-over modes and invalid geometry remain unsupported.
The plan uses the resolved scene. The existing loader projects the first
enabled ordinary Layer Blur and is not changed into a multi-blur stack.
Backdrop, ordered Shader, sibling mask and unavailable PNG diagnostics remain
on their existing paths. Clipboard Copy as SVG, layer-menu routing, codegen,
text metrics, presentation, and other file exports do not opt in to the
filter plan. The comparison here is SVG-to-SVG. It does not assert Skia or
CanvasKit raster kernel parity.

## Replay on the synthetic project

Build from the checkout without loading an existing user file.

```sh
r35="$PWD/target/r35-layer-blur-svg-receipts"
fixture="$PWD/crates/op-render-export/tests/fixtures/r35-layer-blur.op"
mkdir -p "$r35/project" "$r35/negative" "$r35/site/pkg" "$r35/reopen"
cp "$fixture" "$r35/project/r35-layer-blur.op"
python3 - "$fixture" "$r35/negative/r35-backdrop.op" <<'PY'
import pathlib, sys
src, dst = map(pathlib.Path, sys.argv[1:])
dst.write_text(src.read_text().replace('"type": "blur"', '"type": "background_blur"', 1))
PY
CARGO_TARGET_DIR="$PWD/target/fx04-wasm" CARGO_PROFILE_DEV_DEBUG=0 \
  cargo build --locked --offline --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$r35/site/pkg" \
  "$PWD/target/fx04-wasm/wasm32-unknown-unknown/debug/op_host_web.wasm"
bash tools/stage-web-assets.sh "$r35/site/pkg/assets"
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
cargo build --locked --offline -p op-host-desktop --bin openpencil-desktop
OP_R35_SVG_RECEIPTS="$r35" cargo test --locked --offline \
  -p op-host-desktop --test svg_layer_blur_receipt
```

Serve each scratch copy in a separate shell on loopback, with a separate
profile and a free port. The second command below is the negative test.

```sh
OPENPENCIL_DEV_PROFILE_DIR="$r35/profile" OPENPENCIL_DEV_INSTANCE_PORT=18971 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r35/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18970 \
  "$r35/project/r35-layer-blur.op" --host 127.0.0.1
OPENPENCIL_DEV_PROFILE_DIR="$r35/profile-negative" OPENPENCIL_DEV_INSTANCE_PORT=18973 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r35/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18972 \
  "$r35/negative/r35-backdrop.op" --host 127.0.0.1
```

1. On the positive Web workspace, use **File → Export Image → SVG → Export**
   with no selection and preserve the unmodified download as `web-page.svg`.
   Select **R35 Blur Board** in Layers and use the Inspector **Export Layer**
   button with SVG format. Preserve the original download as `web-board.svg`.
   The native integration test writes `desktop-page.svg`, `desktop-board.svg`,
   and `desktop-leaf.svg` from the real configured desktop file pipeline. It
   does not exercise the macOS save dialog.
2. On the negative Web workspace, repeat the File path. Verify the backdrop
   diagnostic and that the browser received no download. The native negative
   test asserts the same error rather than crossing over to PNG export.
3. Preserve the five reference downloads and their reopened Inspector
   snapshots named in `svg-layer-blur-proof.py`. Check the original XML, then
   reopen the actual files at 1× and 2×. The reported Web and desktop bytes
   matched for each common scope in this run.

   ```sh
   python3 scripts/render-parity/svg-layer-blur-proof.py "$r35"
   cp scripts/render-parity/svg-layer-blur-view.html "$r35/reopen/index.html"
   cp "$r35/"{web-page,web-board,desktop-page,desktop-board,desktop-leaf}.svg "$r35/reopen/"
   cp "$r35/"pen-r*.svg "$r35/reopen/"
   python3 -m http.server --bind 127.0.0.1 --directory "$r35/reopen" 18974
   ```

4. In a browser at `http://127.0.0.1:18974/`, verify `html[data-r35="ok"]`
   and inspect `window.r35Evidence`. The triangle and overlay are sharp. The
   blue halo has partial alpha outside its body and the rotated blur stops at
   the frame edge. The zero-value red rectangle has no halo. This is a browser
   reopening the same downloaded/written SVG files at two display sizes, not
   a second product export or a claim about the live GPU canvas.
