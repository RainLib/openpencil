# FX-06 · Same-source CPU restore control (R47)

The same m148 source revision is **not sufficient** to close the independent
MP4 gate. The published arm64 and wasm32 libraries, given identical input
and the same C++ call sequence, retain all three observed composite gaps.
An isolated native relink with two dispatch changes makes every captured
control buffer equal without changing the image, blend, or clip arguments.
It is not an application build or a production fix.

## Exact provenance

- The shipped browser is still CanvasKit 0.40.0, m136
  `5f262bd2cbb40f78659ec32547163fe83117a38d`. Its npm WASM SHA-256 is
  `2abfa191f92f0aee6e0c8e3ff9612294a7721a40761216867c1c059e7993c9d3`.
  Its release script selects the wasm target and the release defaults, but
  the stripped shipped module does not establish the exact compiler or
  complete optimization flags.
  [npm metadata](https://registry.npmjs.org/canvaskit-wasm/0.40.0)
  [Pinned CanvasKit compile script](https://skia.googlesource.com/skia/+/5f262bd2cbb40f78659ec32547163fe83117a38d/modules/canvaskit/compile.sh)
- The arm64 and wasm32 comparison archives come from rust-skia 0.97.2 with
  the same `gl-jpegd-jpege-pdf-textlayout` suffix and rust-skia revision
  `da8fc6731fc439bc3b6aa90d63506a808f806b26`. Its Skia gitlink is
  `3f465e408337f13a543849ec70c767b2c5e6eeb3` (m148). The arm64 library
  was checked against the actual product cache. The selected WASM archive
  objects identify Clang 19 at `df762a1643bb5b0b3c907611d118c82d4b68a39d`
  and list no `simd128` target feature. Emscripten 3.1.59 has that compiler
  revision and linked the tiny probe. Published workflows build release
  artifacts with `SKIA_DEBUG=0`. They do not lock an identical platform
  compiler, native GN/Ninja command line, or binary optimization set.
  [Release assets and digests](https://github.com/rust-skia/skia-binaries/releases/tag/0.97.2)
  [Pinned source gitlink](https://api.github.com/repos/rust-skia/rust-skia/contents/skia-bindings/skia?ref=da8fc6731fc439bc3b6aa90d63506a808f806b26)
  [WASM workflow](https://github.com/rust-skia/rust-skia/blob/da8fc6731fc439bc3b6aa90d63506a808f806b26/.github/workflows/wasm-binaries.yaml)

## Build the two small probes

Use the [R46 captured restore inputs and controls](mp4-independent-recheck.md)
and the exact m148 Skia source headers, such as the already populated
`skia-bindings-0.97.2/skia` cache. Verify those source files against
the gitlink above. Select the product archive from Cargo's actual
`build-script-executed.linked_paths` as described in
[R20](raster-build-control.md#replay-on-apple-silicon), not via a first
matching target directory.

```sh
r46="$PWD/target/r46-fx06-independent-gate-receipts"
r47="$PWD/target/r47-skia-composite-control-receipts"
mkdir -p "$r47"
release=https://github.com/rust-skia/skia-binaries/releases/download/0.97.2
prefix=skia-binaries-da8fc6731fc439bc3b6a
suffix=gl-jpegd-jpege-pdf-textlayout.tar.gz
curl -fsSL --max-time 40 --max-filesize 19500000 \
  "$release/$prefix-aarch64-apple-darwin-$suffix" -o "$r47/arm64.tar.gz"
curl -fsSL --max-time 40 --max-filesize 12500000 \
  "$release/$prefix-wasm32-unknown-emscripten-$suffix" -o "$r47/wasm32.tar.gz"
printf '%s  %s\n' c4c5d5059ab9226aaf3d5337a8fd42ef0e42e9fe3cbc3c8da4310b4a3a1e4254 "$r47/arm64.tar.gz" | shasum -a 256 -c
printf '%s  %s\n' ed1efc1780b005da0ae4b876f4dde90ed70ff21fe39f6a0ce6efc011b9dd2f84 "$r47/wasm32.tar.gz" | shasum -a 256 -c
mkdir -p "$r47/arm64-libs" "$r47/wasm32-libs"
tar -xzf "$r47/arm64.tar.gz" -C "$r47/arm64-libs"
tar -xzf "$r47/wasm32.tar.gz" -C "$r47/wasm32-libs"
arm="$r47/arm64-libs/skia-binaries/libskia.a"
wasm="$r47/wasm32-libs/skia-binaries/libskia.a"
cmp "$arm" "$product_skia/libskia.a"
```

Use an existing Emscripten 3.1.59 SDK or extract its pinned official
macOS arm64 archive under the receipt directory. The compressed SDK is
242,697,816 bytes. This size is for a local toolchain, not a Skia rebuild.

```sh
sdk_rev=e20ee09a8a740544c4bc6de5d4ba5f81f74b74d6
curl -fsSL --max-time 54 --max-filesize 250000000 \
  "https://storage.googleapis.com/webassembly/emscripten-releases-builds/mac/$sdk_rev/wasm-binaries-arm64.tar.xz" \
  -o "$r47/emsdk.tar.xz"
printf '%s  %s\n' e17553bca5d00b30c920595e785281627e973f9e7e14c5dc0a73c355ccafe113 "$r47/emsdk.tar.xz" | shasum -a 256 -c
mkdir -p "$r47/emsdk"
tar -xf "$r47/emsdk.tar.xz" -C "$r47/emsdk"
sdk="$r47/emsdk/install"
export EM_CONFIG="$r47/emscripten.config" EM_CACHE="$r47/em-cache"
printf "LLVM_ROOT = '%s/bin'\nBINARYEN_ROOT = '%s'\nNODE_JS = '%s'\n" \
  "$sdk" "$sdk" "$(node -p 'process.execPath')" > "$EM_CONFIG"
"$sdk/bin/clang++" --version
```

The wrapper builds with C++20, `-O2 -DNDEBUG`. It checks exact initial
pixels, wraps tightly packed sRGB premultiplied RGBA8888 CPU storage,
sets the captured rounded clip where requested and draws the captured
image with nearest default sampling in device space. Both use the same
identity device matrix. R46's measured Web reset residual was already a
negative control. Preserve both Vector source/parent pairs separately.

```sh
script="$PWD/scripts/render-parity"
python3 "$script/skia-restore-control.py" prepare "$r46" "$r47"
clang++ -std=c++20 -O2 -DNDEBUG -I "$skia_src" "$script/skia-restore-probe.cpp" "$arm" -lz \
  -framework CoreFoundation -framework CoreGraphics -framework CoreText \
  -framework ApplicationServices -framework OpenGL -o "$r47/probe-arm64"
env -u EMCC_CFLAGS "$sdk/emscripten/em++" -std=c++20 -O2 -DNDEBUG \
  -I "$skia_src" "$script/skia-restore-probe.cpp" "$wasm" \
  -sENVIRONMENT=node -sNODERAWFS=1 -sALLOW_MEMORY_GROWTH=1 -o "$r47/probe-wasm.js"
python3 "$script/skia-restore-control.py" run "$r47" native "$r47/probe-arm64"
python3 "$script/skia-restore-control.py" run "$r47" wasm node "$r47/probe-wasm.js"
python3 "$script/skia-restore-control.py" compare "$r46" "$r47"
```

These are standalone CPU binaries, not two browser exports. No WebGL or
CanvasKit bridge is used in the m148 WASM probe.

## Two-object causal control on arm64

The native backtrace for the 1×1 enters the sprite fast path and calls
`neon::blit_row_s32a_opaque`. The AA cases enter
`SkRasterPipelineBlitter::blitAntiH` through `SkAAClipBlitter`. The pinned
implementation can pre-scale coverage before SrcOver or lerp after DstIn.
Rebuild exactly the same two object files at defaults as a compiler
control, then switch their dispatch independently:

- In `SkBlitRow_opts.cpp`, select the portable row after the feature and
  base vector headers have established the arm64 types.
- In `SkOpts.cpp`, select `SKRP_CPU_SCALAR` for the dispatch tables. That
  path does not generate low-precision pipeline stages.

Link those objects ahead of the unchanged archive in four scratch
executables. The link maps record which objects were chosen. No private
runtime globals are written.
[Row implementation](https://github.com/rust-skia/skia/blob/3f465e408337f13a543849ec70c767b2c5e6eeb3/src/opts/SkBlitRow_opts.h)
[Pipeline implementation](https://github.com/rust-skia/skia/blob/3f465e408337f13a543849ec70c767b2c5e6eeb3/src/opts/SkRasterPipeline_opts.h)

```sh
bash "$script/skia-restore-native-controls.sh" "$skia_src" "$arm" "$r47"
python3 "$script/skia-restore-control.py" compare "$r46" "$r47" --native-controls
jq -e 'length == 14 and all(.[]; .nativeControls["native-both"].changedPixelsVsWasm == 0)' \
  "$r47/matched-comparison.json"
```

| Input / reported channel | m148 arm64 default (or default rebuild) | m148 WASM (equals m136 CanvasKit) | Portable row only | Scalar pipeline only | Both |
| --- | --- | --- | --- | --- | --- |
| 1×1 SrcOver, blue | 94 | 93 | 93 | 94 | 93 |
| Alpha AA SrcOver, blue | 41 | 42 | 41 | 42 | 42 |
| Vector AA DstIn, green (each input pair) | 5 | 6 | 5 | 6 | 6 |

The default rebuild matches the released native archive on all 14 whole
buffers. The two switches together match the WASM on all 14. White
coverage (82 and 242), unclipped 1×1 DstIn and both Vector hard/no-clip
arms stay equal. The published WASM and pinned CanvasKit already match
on all 14, so a same-revision browser update alone is not a fix for
these CPU probes. This does not infer a specific compiler instruction or
promise equality on other scenes, targets or GPU paths.

## Product boundary

The strict gate replayed on the original R46 independent downloads still
exits 101, first at frame 0 Y `(324,22)`, maximum decoded I420 4/255.
R47 did not run a modified application, rerender the full draft, or
validate live preview, PNG or prototype under changed dispatch. Do not
ship a global scalar option. The next bounded step is to validate the
remaining captured restore sites and then test rounding compatibility
limited to the independent CPU export, with an unmodified 13-frame
fixture, performance, preview, PNG and prototype controls.
The existing explicit R23 unified export remains a distinct mode.
