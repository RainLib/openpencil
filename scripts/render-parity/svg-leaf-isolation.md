# R42 · Standalone SVG leaves inside a clipping Frame

## Reference measured in Pen

Open [Pen](https://app.pen.dev/) in a new anonymous isolated browser profile.
Start a blank document and go offline before editing. Use a synthetic
500×350 unrounded Frame, turn on Clip Content, and add the following as
direct children. Export SVG from Inspector for each object in both positions.

| Leaf | Inside → crossing (Frame-local x, y) | Standalone SVG in both positions |
| --- | --- | --- |
| 100×70 solid rectangle, corner radius 12 | (53, 60) → (454, 60) | `0 0 100 70`, one native rounded rectangle, no ancestor clip |
| 104×84 solid whole ellipse, Layer Blur 10 | (230, 169) → (440, 169) | `0 0 134 114`, native ellipse, translation (15, 15), no ancestor clip |

The inside and crossing SVGs were byte-identical for each leaf. The ellipse
kept `stdDeviation="5"` in an object-local user-space filter at
`(-15,-15,134,114)`. The selected Frame with Clip Content on exported at
500×350 with an outer `clipPath`. Toggling **only** Clip Content off gave
559×350 and no clip, with the same leaf silhouettes and blur. This control
does not depend on a mask or a background-sampling effect.

Re-enable Clip Content and change **only the Frame** angle to 25°. Inspector
then showed the inherited 25° for both leaves. The clipped Frame exported at
601.0703×528.5169. The standalone rectangle (120.2141×105.7034) and ellipse
(169.6237×159.9499) kept the inherited rotation but no clip. Their SVG
matrices have coefficients `0.906308 -0.422618 0.422618 0.906308` and
different translations to normalize each viewport. No child rotation was
edited.

## Supported OpenPencil slice

Only File and Inspector SVG export of a **single** eligible leaf opts out of
the ancestor clip. That leaf must be a direct child of a top-level,
unrounded, non-mirrored clipping Frame and either an unstroked single-solid
rectangle without a positive blur, or a whole ellipse with an already
supported positive [Layer Blur](svg-blur-shapes.md). Both Frame and leaf
transformations still go through the existing writer. The node geometry,
opacity and local filter are not flattened. OpenPencil retains its existing
absolute `viewBox` convention, unlike Pen's normalized origin.

Selecting the Frame instead, or exporting the page, retains the Frame's clip
and paint order. This change does not generalize to nested selection, paths,
strokes, gradients, mirrors, multiple-node selection or inline PNGs. The
previous rules still apply in those cases. Mask, backdrop, ancestor
compositing, Shader and unsupported image inputs still go through their
original preflight. Copy as SVG uses the original contextual selection.

## Local product replay

Prepare only the synthetic fixture and two separate negative derivatives.

```sh
r42="$PWD/target/r42-svg-leaf-isolation-receipts"
fixture="$PWD/crates/op-render-export/tests/fixtures/r42-svg-leaf-isolation.op"
mkdir -p "$r42/project" "$r42/negative" "$r42/site/pkg" "$r42/reopen"
cp "$fixture" "$r42/project/r42-svg-leaf-isolation.op"
python3 - "$fixture" "$r42/negative" <<'PY'
import json, pathlib, sys
fixture, output = map(pathlib.Path, sys.argv[1:])
doc = json.loads(fixture.read_text())
children = doc["children"][0]["children"]
glow = next(c for c in children if c["id"] == "glow-cross")
glow["effects"][0]["type"] = "background_blur"
(output / "r42-backdrop.op").write_text(json.dumps(doc))
glow["effects"][0]["type"] = "blur"
children.append({
    "type": "rectangle", "id": "sibling-mask", "maskType": "alpha",
    "x": 212, "y": 18, "width": 46, "height": 76,
    "fill": [{"type": "solid", "color": "#000000"}],
})
(output / "r42-mask.op").write_text(json.dumps(doc))
PY
CARGO_TARGET_DIR="$PWD/target/fx04-wasm" CARGO_PROFILE_DEV_DEBUG=0 \
  cargo build --locked --offline --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$r42/site/pkg" \
  "$PWD/target/fx04-wasm/wasm32-unknown-unknown/debug/op_host_web.wasm"
bash tools/stage-web-assets.sh "$r42/site/pkg/assets"
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
cargo build --locked --offline -p op-host-desktop --bin openpencil-desktop
OP_R42_SVG_RECEIPTS="$r42" cargo test --locked --offline \
  -p op-host-desktop --test svg_leaf_isolation_receipt
cargo test --locked --offline -p op-editor-ui --lib svg_export::
```

Run one product workspace at a time, or use separate local shells and
unused loopback ports. This starts the real Web build with the positive
fixture, not an export API test harness.

```sh
OPENPENCIL_DEV_PROFILE_DIR="$r42/profile-main" OPENPENCIL_DEV_INSTANCE_PORT=18983 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r42/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18982 \
  "$r42/project/r42-svg-leaf-isolation.op" --host 127.0.0.1
```

1. At `http://127.0.0.1:18982/`, export **File → Export Image → SVG → Export**
   with no selection and with **Crossing Plain** selected. Keep the raw
   downloads as `web-page.svg` and `web-plain-cross.svg`.
2. In Layers, select **Crossing Glow**, **Inside Plain**, **Inside Glow** and
   **R42 Clip Frame** in turn. Choose SVG and click the bottom Inspector's
   export button, scrolling within Inspector if needed. Keep the originals
   as `web-glow-cross.svg`, `web-plain-inside.svg`, `web-glow-inside.svg`,
   and `web-frame.svg`. The native receipt writes the corresponding
   `desktop-*.svg` files through configured file export and separately
   writes rotated-leaf controls. It does not use the OS save picker.
3. Restart with a separate profile and each negative fixture, or run
   concurrently on fresh port pairs (for example 18984/18985 and
   18986/18987). Try File SVG with **Crossing Glow** selected on the backdrop
   fixture and **Crossing Plain** on the mask fixture. The existing diagnostic
   must appear and there must be no download.
4. Preserve the real Pen downloads as `pen-{plain,ellipse}-{inside,cross,rot}.svg`
   and `pen-frame-{clipped,open,rot}.svg`, plus the Orca Inspector snapshots
   (`pen-*-export-ready.json`). Verify their original XML, then reopen all
   original files in the browser.

   ```sh
   python3 scripts/render-parity/svg-leaf-isolation-proof.py "$r42"
   cp scripts/render-parity/svg-leaf-isolation-view.html "$r42/reopen/index.html"
   cp "$r42"/pen-*.svg "$r42"/web-*.svg "$r42"/desktop-*.svg "$r42/reopen/"
   python3 -m http.server --bind 127.0.0.1 --directory "$r42/reopen" 18988
   ```

5. Visit `http://127.0.0.1:18988/` and check `html[data-r42="ok"]` and
   `window.r42Evidence`. The probes sample actual reopened RGBA at 1× and
   2×. The OpenPencil Frame boundary is x=340; the reference Frame boundary
   is x=500. A transparent canvas margin permits probing outside the
   Frame SVG's viewport without altering its bytes. The rounded corner
   stays clear. The rectangle is opaque past the Frame only in the leaf
   or clip-off output. The elliptical halo is partially transparent past
   the Frame only where it was retained. This measures one browser's SVG
   reopening, not independent Skia/CanvasKit raster output or other readers.
