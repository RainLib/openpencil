# R30 · Local PNG patches in File and Inspector SVG

## What the reference exported

In an isolated anonymous Pen Web profile at 1298×1029 CSS pixels and DPR 2,
create a disposable offline frame with a closed Pen-tool path, a blurred
rectangle, and a separate rectangle filled with the fixture PNG. Use the
Inspector's SVG export. Do not use Copy as SVG and do not use an existing file.

The measured 520×387 selection kept the black `<path>` and serialized the
simple Layer Blur as `<feGaussianBlur stdDeviation="2">` in a 204×132 filter
region at (−6, −6). The blur-only download had no `<image>`. The third layer
added a 64×40 PNG in `<defs>`, a 3× `<use>` at (226, 234) and a 192×120 clip.
The 138 embedded bytes equal `fixtures/r30-svg-file/素材/定位.png`, including
its transparent border and alpha values 0, 160 and 255. Anonymous local shader
upload failed to resolve the shader file. These downloads do not establish
Pen's behavior for Shader, backdrop, or mask export.

## OpenPencil subset

File and Inspector SVG use the existing active-page or single-selection scene.
A source-over rectangular PNG leaf can be painted on a transparent CPU surface
at one pixel per document unit, then placed at the same paint position as one
inline PNG. The patch bakes image placement, opacity, and the leaf's corner
clip. The surrounding path, text, and rectangle elements stay vector. The
normal viewBox and selection ancestor geometry are preserved. The File
snapshot is ordered back-to-front to match the painter. Clipboard Copy as SVG,
code generation, and other formats retain their own paths.

The exporter uses only already resolved PNG data. It does not resolve paths,
request remote files, use thumbnails, or write PNG bytes back to the document.
Unresolved or corrupt input, unsupported blends or effects, and selected mask
runs fail with a diagnostic and no file. A backdrop is not an isolated source.
This slice does not support image fill stacks, image-filled containers,
stroked or independently transformed image leaves, non-PNG media,
SVG filters, or arbitrary shaders. Pen's measured vector Layer Blur remains
unsupported in this File subset. Local surfaces have a 4096-pixel side cap
and an 8 Mi-pixel cumulative area budget per export. The source limit is 8
Mi-pixels, 8192 per side and 12 MiB of base64. SVG remains scalable, but the
embedded patch is fixed at 1× and is not a high-DPI raster export.

## Replay

Build and stage only an owned fixture copy. The PNG resolves via the existing
file-bound project directory. No change to a project grant is needed.

```sh
r30="$PWD/target/r30-hybrid-svg-receipts"
fixture="$PWD/crates/op-render-export/tests/fixtures/r30-svg-file"
mkdir -p "$r30/project" "$r30/missing" "$r30/site/pkg" "$r30/reopen"
cp -R "$fixture/." "$r30/project/"
cp "$fixture/r30-局部合成.op" "$r30/missing/r30-missing.op"
CARGO_TARGET_DIR="$PWD/target/fx04-wasm" CARGO_PROFILE_DEV_DEBUG=0 \
  cargo build --locked --offline --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$r30/site/pkg" \
  "$PWD/target/fx04-wasm/wasm32-unknown-unknown/debug/op_host_web.wasm"
bash tools/stage-web-assets.sh "$r30/site/pkg/assets"
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
cargo build --locked --offline -p op-host-desktop --bin openpencil-desktop
OP_R30_SVG_RECEIPTS="$r30" cargo test --locked --offline \
  -p op-host-desktop --test svg_file_receipt
```

In separate shells, start the host only on loopback. Use a fresh profile and a
free port for each copy. The missing one intentionally has no sibling PNG.

```sh
OPENPENCIL_DEV_PROFILE_DIR="$r30/profile" OPENPENCIL_DEV_INSTANCE_PORT=18965 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r30/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18964 \
  "$r30/project/r30-局部合成.op" --host 127.0.0.1
OPENPENCIL_DEV_PROFILE_DIR="$r30/profile-missing" OPENPENCIL_DEV_INSTANCE_PORT=18967 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r30/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18966 \
  "$r30/missing/r30-missing.op" --host 127.0.0.1
```

1. Open the first host in an isolated browser and confirm the path, text, and
   two-tone image are editable in the layer tree. With no selection, use
   **File → Export Image → SVG → Export** and preserve the actual download as
   `web-page.svg`. Select **R30 Hybrid Board** in Layers and use **Inspector →
   Export Layer** with SVG selected. Preserve that download as
   `web-selection.svg`. The yellow page-only rectangle must be absent there.
2. At the second host, repeat **File → Export Image → SVG → Export**. An
   explicit PNG diagnostic and no new download are required. The product
   must not fall through to another export endpoint or format.
3. Preserve the original Pen downloads as `pen-layer-blur.svg` and
   `pen-hybrid.svg`. Copy the fixture source PNG as `r30-proof-pixels.png`.
   Run the narrow XML and independent PNG decoder checks. FFmpeg needs the
   `png_pipe` demuxer and PNG decoder. The script does not re-export a file.

   ```sh
   cp "$fixture/素材/定位.png" "$r30/r30-proof-pixels.png"
   python3 scripts/render-parity/svg-file-proof.py "$r30" --ffmpeg /path/to/ffmpeg
   cp scripts/render-parity/svg-file-view.html "$r30/reopen/index.html"
   cp "$r30/"{web-page,desktop-page,web-selection,desktop-selection}.svg "$r30/reopen/"
   python3 -m http.server --bind 127.0.0.1 --directory "$r30/reopen" 18968
   ```

4. Open `http://127.0.0.1:18968/` and check `html[data-r30="ok"]` and
   `window.r30Evidence`. All four SVGs should reopen unchanged. The independent
   green path and the translucent blue above the yellow vector must sample
   as `[53,173,115,255]` and `[84,173,192,255]`, respectively.

The native integration test invokes the actual configured export API from the
desktop build with the normal project loader. It does not exercise the macOS
save picker. The Web download uses CanvasKit's CPU raster surface, not the
live editor GPU image or the local daemon's native export API. In the recorded
run, both scopes had matching placement and interior landmarks but 757 of
10,240 embedded pixels differed between the two hosts. Maximum raw straight
RGBA differences were `[96,85,142,62]`. This is not a pixel-identical cross-end
claim and does not change the independent MP4 gate.
