# FX-06 · Same-native-build raster control (R20)

R20 replays the 1×1 SrcOver and the Alpha SrcOver / Vector DstIn AA
restores measured in [R16](raster-tail.md). It does not change the scene,
renderers, encoder inputs or strict acceptance test. Both sides receive the
same source and destination bytes for each replay. The Vector case is run
twice, once with each host's captured input, not with mixed inputs.

## Binary and pixel identity

- **Web binary.** Both repository artifacts are byte-identical to
  `package/bin/` in `canvaskit-wasm@0.40.0`, checked against the registry's
  tarball integrity. The WASM SHA-256 is
  `2abfa191f92f0aee6e0c8e3ff9612294a7721a40761216867c1c059e7993c9d3`.
  The package's publish `gitHead` is `5f262bd2cbb40f78659ec32547163fe83117a38d`
  (Skia milestone 136). The `canvaskit/0.40.0` tag is its direct child
  `482de011c920d85fdbe21a81c45852655df6a809` and changes release/package
  metadata rather than raster source files. The WASM declares 32-bit
  linear memory. Its stripped custom sections supply no compiler or
  target feature record, so this does not identify the precise compiler
  flags or rule out SIMD. The CPU replay loaded the exact JS/WASM bytes
  in arm64 Node 26.13.0 / V8 14.6 on macOS 26.7.3, not a browser GPU export.
  [npm release metadata](https://registry.npmjs.org/canvaskit-wasm/0.40.0)
  [Skia milestone at publish revision](https://skia.googlesource.com/skia/+/5f262bd2cbb40f78659ec32547163fe83117a38d/include/core/SkMilestone.h)
  [Upstream release tag](https://chromium.googlesource.com/skia.git/+/refs/tags/canvaskit/0.40.0)
- **Native binary.** The macOS `openpencil-desktop`/daemon and replay
  executable are Mach-O arm64. `skia-safe` and `skia-bindings` are `0.97.2`
  (crate VCS revision `da8fc6731fc439bc3b6aa90d63506a808f806b26`, packaged
  with `dirty: true`). The link actually used the release cache key
  `da8fc6731fc439bc3b6a-aarch64-apple-darwin-gl-jpegd-jpege-pdf-textlayout`.
  Its Skia dependency tag `m148-0.97.0` resolves to
  `3f465e408337f13a543849ec70c767b2c5e6eeb3`. The Cargo-reported `libskia.a`
  and `libskia-bindings.a` used by the diagnostic and the desktop build
  both matched byte for byte. The `libskia.a` SHA-256 is
  `d8754bf3d13c9bd170a41e660bfda8c696fb82e7618b56bda0b4326a120cbf0d`.
  An `args.gn` left in a cached build directory is not authoritative for
  a downloaded archive. No local Skia source rebuild was needed.
  [rust-skia binary release](https://github.com/rust-skia/skia-binaries/releases/tag/0.97.2)
  [Skia m148 source](https://github.com/rust-skia/skia/tree/3f465e408337f13a543849ec70c767b2c5e6eeb3)
- **Pixel representation.** Explicit sRGB `RGBA8888` premultiplied, tightly
  packed rows, CanvasKit direct CPU raster memory and native `wrap_pixels`.
  The harness checks both raw input buffers after creating the surface and
  image. Full-opacity, integer-aligned image restores use the same blend
  and the captured rounded clip / transforms. The tiny SrcOver uses
  identity and no clip. The separate opaque-white/transparent-destination
  control measures the effective AA clip (82 at Alpha, 242 at Vector).

## Replay on Apple Silicon

Use the original R16 evidence directory containing `raster-tail.json`,
`restore-inputs.json`, the named input RGBA files and both default restore
directories. If missing, reconstruct it using [the R16 workflow](raster-tail.md).
For the naked 1×1 alone, the [standalone R16 recipe](raster-tail.md#the-one-pixel-reproduction)
produces the inputs without a browser, project file or a full export.
The subsequent comparison script expects the full R16 receipt for the
64-point mapping. Pick a fresh output directory, separate from R16.

```sh
r16="$PWD/target/r16-raster-tail-receipts"
r20="$PWD/target/r20-raster-control-receipts"
python3 scripts/render-parity/raster-build-control.py prepare "$r16" "$r20"
export OP_MP4_ATTRIBUTION_DIR="$r20"
node scripts/render-parity/raster-tail-restore.mjs

# Reuse the cached target and the native product's existing binary archive.
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop" CARGO_PROFILE_DEV_DEBUG=0
cargo build --locked --offline -p op-host-desktop --bin openpencil-desktop \
  --message-format=json > "$r20/native-product-build.jsonl"
cargo test --locked --offline -p op-render-export \
  --features raster-build-control,op-host-native/gl-host --lib \
  --no-run --message-format=json > "$r20/native-control-build.jsonl"
skia_dir() {
  jq -rs '.[] | select(.reason=="build-script-executed" and
    (.package_id | contains("skia-bindings@0.97.2"))) |
    .linked_paths[] | select(endswith("/out/skia")) | ltrimstr("native=")' "$1"
}
product_skia=$(skia_dir "$r20/native-product-build.jsonl")
control_skia=$(skia_dir "$r20/native-control-build.jsonl")
test -d "$product_skia" && test -d "$control_skia" || exit 1
cmp "$product_skia/libskia.a" "$control_skia/libskia.a" || exit 1
cmp "$product_skia/libskia-bindings.a" "$control_skia/libskia-bindings.a" || exit 1
control_bin=$(jq -rs '.[] | select(.target.name=="op_render_export" and
  .profile.test and .executable!=null) | .executable' "$r20/native-control-build.jsonl")
test_name='motion::render::mp4_attribution::raster_tail::build_control::capture_raster_same_build_control'
for mode in default force-pipeline force-highp; do
  OP_R20_NATIVE_MODE="$mode" "$control_bin" "$test_name" \
    --exact --ignored --nocapture --test-threads=1 || exit 1
done
python3 scripts/render-parity/raster-build-control.py compare "$r20"
```

All three invocations use **one executable** and each runs the test alone
in a fresh process. `default` writes neither private flag. `force-pipeline`
changes only `gSkForceRasterPipelineBlitter`, selecting against legacy
blitters. `force-highp` changes only `gForceHighPrecisionRasterPipeline`,
which declines the low-precision raster pipeline. These are distinct
controls. Neither modifies a file or the product binary. The flags are
private, process-global test seams, not a portable host API.
[Blitter selection](https://github.com/rust-skia/skia/blob/3f465e408337f13a543849ec70c767b2c5e6eeb3/src/core/SkBlitter.cpp)
[Sprite blitter selection](https://github.com/rust-skia/skia/blob/3f465e408337f13a543849ec70c767b2c5e6eeb3/src/core/SkBlitter_Sprite.cpp)
[Raster pipeline precision gate](https://github.com/rust-skia/skia/blob/3f465e408337f13a543849ec70c767b2c5e6eeb3/src/core/SkRasterPipeline.cpp)

The optional negative control runs the same published CanvasKit version's
`full` and `profiling` variants. Use the verified tarball if already
available. This bounded fetch is sufficient otherwise, without a package
install, SDK upgrade, or engine rebuild.

```sh
curl -fsS --max-time 12 https://registry.npmjs.org/canvaskit-wasm/0.40.0 \
  -o "$r20/canvaskit-npm.json" || exit 1
tgz="$r20/canvaskit-wasm-0.40.0.tgz"
curl -fsS --max-time 24 --max-filesize 14000000 \
  https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.40.0.tgz -o "$tgz" || exit 1
test "sha512-$(openssl dgst -sha512 -binary "$tgz" | openssl base64 -A)" = \
  "$(jq -r .dist.integrity "$r20/canvaskit-npm.json")" || exit 1
pkg="$r20/canvaskit-package"
mkdir -p "$pkg"
tar -xzf "$tgz" -C "$pkg" \
  package/bin/{canvaskit.js,canvaskit.wasm,full/canvaskit.js,full/canvaskit.wasm,profiling/canvaskit.js,profiling/canvaskit.wasm}
for asset in canvaskit.js canvaskit.wasm; do
  cmp "crates/op-host-web/assets/canvaskit/$asset" "$pkg/package/bin/$asset" || exit 1
done
for variant in full profiling; do
  OP_R20_CANVASKIT_DIR="$pkg/package/bin/$variant" OP_R20_WEB_VARIANT="$variant" \
    node scripts/render-parity/raster-tail-restore.mjs || exit 1
done
python3 scripts/render-parity/raster-build-control.py compare "$r20"
```

`build-control.json` checks both baseline restores against R16 byte for
byte. It records the 4-byte probes, whole-tile residuals, and the subset
of changed coordinates originally introduced in the matching scene stage.
Every replay also leaves a raw `.rgba` buffer for independent inspection.

## Observed results

| Replay | Default native | Vendored Web | Only native `force-highp` | Whole-tile native vs Web differences after `force-highp` |
| --- | --- | --- | --- | ---: |
| 1×1, no clip, SrcOver | `[10,20,94,138]` | `[10,20,93,138]` | `[10,20,94,138]` | 1 → 1 |
| Alpha AA SrcOver `(327,26)`, 216×207 | `[13,27,41,101]` | `[13,27,42,101]` | `[13,27,42,101]` | 23 → 0 |
| Vector AA DstIn `(352,137)`, 169×92, each input replayed separately | `[233,5,222,233]` | `[233,6,222,233]` | `[233,6,222,233]` | 1 → 0 in each replay |

`force-pipeline` alone changed no bytes. Neither flag changed the white
coverage controls. The two distinct CanvasKit variant binaries each
matched the vendored binary on all seven staged outputs. In the real
frame's original 64 differing positions, 14 first differed at Alpha
restore and one at Vector restore. All 15 match after the single native
precision switch **in the isolated stage replays**. The naked 93/94
disagreement persists with the same input color as at the first Alpha
position but is not explained by that switch. The test isolates a
precision-path-sensitive class among the AA restores. It does not prove
which path CanvasKit used, why 93/94 differs, or a fix for the other
positions or the full board.

No verified same-source native/WASM pair was locally available. If one can
be supplied with revision, target, optimization settings and binary hashes,
the smallest next control is to replay the same four cases from the same
source revision on arm64 desktop and wasm32 CPU. Record the default bytes
before trying one precision toggle at a time on the disagreeing target.
Require agreement on the 1×1 and both AA restores before spending a new
full-scene run. Different npm variants of m136 versus native m148 cannot
separate revision, compiler, target and dispatch. No whole-scene rerender
with experimental switches was done. The unchanged strict gate, rerun on
the original 13-frame Web/daemon downloads, still fails at frame 0 Y
`(324,22)`, 40 vs 41, with a maximum I420 difference of 4/255.

## Delivery choices

| Choice | Files and I/O | Offline and running cost | What it establishes |
| --- | --- | --- | --- |
| Require independent Web + native raster equality | Keeps `.op` and assets local and preserves both export routes | Both remain standalone offline. Maintaining pinned builds, dependencies and an independent per-architecture CPU-frame gate costs engineering and CI time. | Exactness must be shown on both paths before encoding. Matching revisions alone is insufficient. Not demonstrated here. |
| Offer a named canonical export route | Both callers use the same pinned renderer, encoder, assets/fonts and evaluated settings. A Web client could pass the document and authorized media over loopback to a local daemon and receive the final file. No need to transmit frames or encode twice. | Works offline with a running, compatible daemon. Standalone offline Web cannot use this route without a host. An identical bundled export runtime on both hosts is a separate option if fully standalone offline is essential, with distribution, integration, CPU and memory costs to measure. | Tests exactness of the delivered file through one implementation, not agreement between the two editor engines. |
| Retain current independent exports as the offline fallback | No new transfer, packaging or daemon requirement for standalone Web | Existing local processing and startup costs | Preserves offline export when the optional exact route is unavailable. Do not label its files bit-identical. |

The existing `POST /api/export/motion` route is a starting seam, not an
R20 implementation. Normal no-audio MP4 on Web still takes the CanvasKit
branch. An opt-in local-daemon mode could reuse the request format, including
request-only project image bindings. Its current JSON/base64 response adds
roughly a third to the encoded payload plus envelope bytes. It would not
need to change the saved `.op` or relay the 4,792,320 raw RGBA bytes in this
13-frame example. Test version, font and asset agreement on the selected
daemon before promising equal file hashes.
[Web motion routing](../../crates/op-host-web/src/dom_io/document_io.rs)
[Request serialization](../../crates/op-host-web/src/file_actions.rs)
[Daemon motion export](../../crates/op-host-services/src/web_canvas_server/export_routes.rs)

If the primary promise is identical **export files**, start with the
explicit canonical route and a file hash gate, without silently swapping
to the independent fallback. If the promise is identical **independent
rasters**, keep the existing strict gate red until genuinely independent
frames pass. Do not ship the native test flag as a fix. It is global, leaves
93/94 unresolved and has no full-board, GPU or performance validation.
