# R39 · Layer Blur on an ellipse or a closed vector

## What Pen emitted

Use a fresh anonymous isolated browser profile and a blank document. Take
the browser offline before editing. At 100% zoom, draw a 532×376 frame with
Clip Content on. With the Pen tool, close a skewed quadrilateral, add a solid
fill and remove the default stroke. Its 192×145 bounds and 17° rotation are
shown in Inspector. Draw a 144×118 whole ellipse at (380, 177) inside the
frame, close to the right clip edge. Set Layer Blur to 12 on the path and 10
on the ellipse. Reselect each object and reopen the Effect to check its value.
Use the real Inspector SVG export for both leaves and the frame. Set the
ellipse's blur to zero and repeat that same leaf export as the control.

| Download | Native SVG element | σ | Filter region x, y, w, h | SVG viewport |
| --- | --- | --- | --- | --- |
| 17° closed path | `<path>` with preserved closed `d` | 6 | −18, −18, 228, 181 | 270.9568×239.7519 |
| Whole ellipse | `<ellipse>` with radii 72 and 59 | 5 | −15, −15, 174, 148 | 174×148 |
| Same ellipse, zero | `<ellipse>` | No filter | No halo | 144×118 |
| Frame | `<path>` and `<ellipse>` under a frame clip | 6 and 5 | Same object-local regions | 532×376 |

The positive filters use `filterUnits="userSpaceOnUse"` and `sRGB`. The
rotated leaf's matrix is `matrix(0.956305 -0.292372 0.292372 0.956305
22.4762 78.6115)`. The standalone ellipse translates by (15, 15), while
the frame copy translates by (380, 177) under the clip. Pen retained the
complete halo when that ellipse was exported alone without its ancestor
clip. It did not flatten either blur into a PNG. The saved-vectors replay
checks partial alpha, the zero control contour, and the frame's clip.

## OpenPencil scope

The File/Inspector layer-filter plan still uses σ = radius / 2 and a 3σ
outset. It now admits two additional solid, unstroked leaf outlines. A whole
ellipse may have the explicit default 360° sweep and zero inner radius. A
path must have a preserved `d` containing one explicitly closed straight-line
contour with a finite, nondegenerate fit on both axes. The existing path
writer fits that outline first, then its enclosing Gaussian operates in
layout units. Its ordinary node transform and any applicable outer clip remain in place.
An ellipse or path does not go through the PNG patch path.

The original R39 capture used the R35 contextual selection. On current code,
[R42](svg-leaf-isolation.md) isolates this direct blurred ellipse while retaining its world transform.
Use `--legacy-contextual-ellipse` when checking the saved pre-R42 downloads.
Arc, donut, open, curved, compound, or anchors-only approximated blur outlines remain
explicitly unsupported. The R35 rectangle and zero behavior, the original
Backdrop/Shader/mask/blend diagnostics, PNG placement and project bindings,
and Copy as SVG retain their separate paths. This is not an
SVG-reader or raster kernel parity claim.

## Local product replay

```sh
r39="$PWD/target/r39-layer-blur-shapes-receipts"
fixture="$PWD/crates/op-render-export/tests/fixtures/r39-blur-shapes.op"
mkdir -p "$r39/project" "$r39/negative" "$r39/site/pkg" "$r39/reopen"
cp "$fixture" "$r39/project/r39-blur-shapes.op"
python3 - "$fixture" "$r39/negative/r39-backdrop.op" <<'PY'
import pathlib, sys
src, dst = map(pathlib.Path, sys.argv[1:])
dst.write_text(src.read_text().replace('"type": "blur"', '"type": "background_blur"', 1))
PY
CARGO_TARGET_DIR="$PWD/target/fx04-wasm" CARGO_PROFILE_DEV_DEBUG=0 \
  cargo build --locked --offline --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$r39/site/pkg" \
  "$PWD/target/fx04-wasm/wasm32-unknown-unknown/debug/op_host_web.wasm"
bash tools/stage-web-assets.sh "$r39/site/pkg/assets"
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
cargo build --locked --offline -p op-host-desktop --bin openpencil-desktop
OP_R39_SVG_RECEIPTS="$r39" cargo test --locked --offline \
  -p op-host-desktop --test svg_blur_shapes_receipt
```

Start the two commands in separate shells using the variables above and
unused loopback ports.

```sh
OPENPENCIL_DEV_PROFILE_DIR="$r39/profile" OPENPENCIL_DEV_INSTANCE_PORT=18977 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r39/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18976 \
  "$r39/project/r39-blur-shapes.op" --host 127.0.0.1
OPENPENCIL_DEV_PROFILE_DIR="$r39/profile-negative" OPENPENCIL_DEV_INSTANCE_PORT=18979 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r39/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18978 \
  "$r39/negative/r39-backdrop.op" --host 127.0.0.1
```

1. With no selection on the positive Web workspace, export **File → Export
   Image → SVG → Export** and keep the real download as `web-page.svg`.
   Select **R39 Shapes Board** in Layers, click the SVG **Inspector → Export
   Layer** button, and keep `web-board.svg`. The desktop test writes the
   configured File output for page, board, and an ellipse selection.
   It does not invoke the macOS save picker.
2. Repeat File SVG on the negative workspace. The existing backdrop message
   and no download are required. The desktop test also verifies a positive
   Layer Blur on an arc cannot silently export a whole oval.
3. Preserve the raw Pen files as `pen-path.svg`, `pen-ellipse.svg`,
   `pen-zero.svg`, and `pen-board.svg`. Keep the Inspector snapshots as
   `pen-path-verified.json`, `pen-ellipse-verified.json`, `pen-zero-verified.json`.
   Run the raw XML verifier and serve the unchanged outputs for pixel probes.

   ```sh
   python3 scripts/render-parity/svg-blur-shapes-proof.py "$r39"
   cp scripts/render-parity/svg-blur-shapes-view.html "$r39/reopen/index.html"
   cp "$r39/"{web-page,web-board,desktop-page,desktop-board,desktop-ellipse,pen-path,pen-ellipse,pen-zero,pen-board}.svg "$r39/reopen/"
   python3 -m http.server --bind 127.0.0.1 --directory "$r39/reopen" 18980
   ```

4. On `http://127.0.0.1:18980/` check `html[data-r39="ok"]` and
   `window.r39Evidence`. The browser reopens and samples the original SVG at
   1× and 2×. The diagonal and elliptical halos have partial alpha. Alpha
   falls to zero after the frame cut. The separate path, overlay, and zero
   ellipse remain sharp. Compare Web and desktop bytes per scope, distinct
   from comparing independent CanvasKit/Skia raster output.
