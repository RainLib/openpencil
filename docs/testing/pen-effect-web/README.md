# CanvasKit Pen Effect host

The Web host installs the [R247 Effect port](../r247-pen-effect-painter.md)
on the mounted editor and compatible child color targets. It starts from
`fd49cac40` with R247 `c1a19e945` and Web Fill `dc0de9496`. No shared interface,
native host, authoring, Gallery, loader admission, or preview changed.

## Binding and transaction

- The bridge adds `penEffectTarget()` and
  `drawPenEffect(token, packet, replay, clipBackdrop)`. The token belongs to
  one live CanvasKit surface/canvas, context epoch and port. The mounted
  root passes the resolved paint camera's zoom (including view transitions)
  and DPR. Compatible layer callbacks rebind before shared paint.
  Play, exports, mask sources, raster fallbacks and
  Fill-coverage scratch do not get a Pen Effect scope.
- Every receiving cut uses the supplied full visual crop and exact
  `painter_to_capture` map on detached transparent RGBA8888. It has no
  active CTM, scissor, root opacity or root backdrop blur. Each replay
  rebinds both ports. Earlier cuts use the same receiver and crop, and
  must strictly decrease their index. Other descendants get the local
  Raster density, not another camera transform.
- Object uses `ContentCapture::image_to_fragment`. SubtreeSdf uses the
  composited alpha of the same Object image through R224/R225, requesting
  mip-normalized input only when it minifies. The output is a signed
  context-owned RGBA_F16 image with alpha one, identical color-space
  metadata and clamp/linear/no mip on the final binding. Object and field
  extents are the shared *virtual* logical extents. Bitmap dimensions and
  the actual lower snapshot dimensions are bound separately.
- The receiver can lease one GPU snapshot of its real lower scene.
  An earlier same-receiver cut can acquire it lazily even when the outer
  shader does not declare Backdrop. The snapshot uses the original
  receiver transform, never the current detached tile. A lower scene
  hidden by a legacy saveLayer or unavailable to a different descendant
  receiver in detached replay is declined. There is no substitution or
  destination CPU readback.
- Shader declarations, reflected uniforms, and all children are checked
  in order before painting the output. Earlier cuts write their own
  Object without root alpha or blend. Outer uses a separate compatible
  RGBA8888 staging surface. It clips only the optional backdrop blur
  to the supplied shape, paints the shader across the full visual rect,
  and commits one image through the active clip with root alpha and blend.
  The output AABB may intersect the device scissor. The Object and field
  allocations do not.
- Failed callbacks abandon open scratch layers and restore the actual
  target. Field, Object, lower-scene snapshot and output staging resources
  are per transaction. Compiled effects can be reused within the same
  context. Loss invalidates tokens and compiled effects and requires a
  fresh surface before opting back in. Whole-editor GL recovery is not
  part of this port.

## Hardware witness

```sh
node docs/testing/r225-web-sdf/check.mjs --pen-effect
```

The existing disposable loopback runner exercised the actual source bridge,
vendored CanvasKit 0.40 and shared SkSL kernels at 1× and 2×. HeadlessChrome
158 used **WebGL2, ANGLE Metal, Apple M5 Pro**. The offsets match the
R222 64 × 48 logical / 80 × 60 visual witness at (−11, −7). Color below is
post-consumer RGBA8, with tolerances of ±3 or ±4 except as asserted in the
fixture. It is not a raw F16 readback.

| Probe | 1× | 2× |
| --- | --- | --- |
| 90° rotated Object in padding | 136/80/119/255 | 136/80/119/255 |
| Shifted sample from outside active ancestor clip | 136/80/119/255 | 136/80/119/255 |
| Scene left unchanged at clipped point | 64/128/191/255 | 64/128/191/255 |
| 180° child effect over independently sampled lower color, inside SDF | 118/109/45/255 | 118/109/45/255 |
| Quarter-alpha source through that earlier cut, outside SDF | 89/109/130/255 | 89/109/130/255 |
| Lower scene blurred only inside the oval | 140/140/140/255 | 134/134/134/255 |
| Shader visible outside the oval | 255/255/0/255 | 255/255/0/255 |
| Left signed-distance / positive X probe | 114/219/127/255 | 112/173/128/255 |
| Right signed-distance / negative X probe | 106/36/127/255 | 108/82/128/255 |
| Top signed-distance / negative Y probe | 114/128/36/255 | 112/128/82/255 |
| Bottom signed-distance / positive Y probe | 106/128/219/255 | 108/128/173/255 |

The fixture also checks wrong/stale/Fill tokens, bad ordering and raster
fields, reused cut index, wrong receiver, absent actual backdrop, a missing
bitmap after F16 generation, and a throwing replay that leaves an open
child color target and mask. Destination pixels are unchanged and a later
cyan draw reaches the original target. Actual `WEBGL_lose_context` during
output-clip preparation after the field, lower image and consumer exist
prevents the commit and subsequent capability requests in both lanes.

The original numeric R225 and Web Fill Chrome fixtures also passed at both
DPRs. Eleven Node bridge/texture/package tests passed with an existing
historical R112 comparison skipped. Rustfmt, bridge module check, file cap,
and Git whitespace checks passed.

| Witness input | SHA-256 |
| --- | --- |
| Vendored CanvasKit WASM | `2abfa191f92f0aee6e0c8e3ff9612294a7721a40761216867c1c059e7993c9d3` |
| `fixture.mjs` | `fe80f1688c28229c9a0e157d25af28a07b06529afd327de5fac2555d9e6e5277` |
| `canvaskit/pen_effect/browser_tests.rs` | `aec2affcad832ea80c9343ad37f8f467d183793dbffde78cd4bb13a7b36e4e45` |

## Coordinator build filters

Run on the existing fixed target, not a new target directory.

```sh
NO_HEADLESS=1 WASM_BINDGEN_TEST_ADDRESS=127.0.0.1:0 \
  CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
  bash scripts/cargo-local-verify.sh test --locked \
  --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit --lib \
  pen_effect_editor_painter_on_canvas_kit -- --nocapture
```

Replay the printed URL with `node docs/testing/pen-sdf-web-fill/replay-wasm.mjs
<url> pen_effect_editor_painter_on_canvas_kit`. The shared paint fixture
projects authored Pen GLSL in memory and covers padded Object, real earlier
cut to nested SDF, composited alpha, 90° node rotation, 1.25× zoom, two DPR
lanes, final clipping and opacity. Recheck
`pen_generated_fill_editor_painter_on_canvas_kit` and the fixed 6 MiB gate
after integrating. The Rust/Wasm suite and size gate were not run here.
The hardware result is for the JS editor bridge, not the mounted Wasm
editor binary or other GPU drivers.

## Integrated Rust/Wasm replay

`289a8fa10` plus `f467b6415` passed both browser fixtures above in
HeadlessChrome 158 using ANGLE Metal on Apple M5 Pro. Each Rust fixture
exercised both DPR 1 and 2. The CanvasKit source Effect and Fill routes
also passed in disposable Chrome. The local Node suites finished 10
current cases with one optional historical comparison skipped. The
Wasm fixtures call the real scene painter, while still projecting the
generated children explicitly without opening normal document admission.

## Same authored file in both editors

[The `.pen` fixture](authored-cut/reference.pen) uses two neighboring GLSL
files and no generated input. The red child extends 18 design units outside a
non-clipping frame. The [first effect](authored-cut/prepare.glsl) turns the
child green. The [second effect](authored-cut/read-cut.glsl) can turn it
magenta only by sampling the green earlier output. Both stages use the normal
file-bound `@content` binding. The Web replay asserts that `/api/mcp/document`
materializes both original sources, that the browser receives the exact
candidate Wasm, and that no remote asset is requested. The desktop capture
is from the ordinary Skia editor window and was converted from Display P3
to sRGB before sampling. The frame position is independently recovered from
two landmarks on each host. This is a paint comparison, not a comparison of
opening cameras or a screenshot of Pen.

| Document probe | macOS Skia | Chrome WebGL2 |
| --- | --- | --- |
| Outside the receiving frame, over the original child | 255/50/191 | 255/51/191 |
| Inside the frame, over the original child | 255/50/191 | 255/51/191 |
| Two points with no child coverage | 16/21/35 | 16/21/35 |

See the [native screenshot](authored-cut/native-editor.png) and
[receipt](authored-cut/native-receipt.json), and the
[Web screenshot](authored-cut/web-editor.png) and
[receipt](authored-cut/web-receipt.json). The local sibling-source/reopen
test, 11 GLSL compiler tests and seven projection tests also passed.

## Optimized candidate

The regular production gate on the fixed `target/web-package-build`
passed at 6,224,097 gzip bytes for the editor, with 67,359 bytes of headroom
under the unchanged 6 MiB limit. Both Wasm modules have zero `env.*` imports.
Figma preparation separately accounts for 382,625 Wasm and 5,147 JS gzip
bytes. The authored-file replay above used this optimized candidate and the
[companion boot replay](authored-cut/web-package-boot.json) verified editor
mount with the companion response held. Neither stable preview was switched.

```sh
node docs/testing/pen-effect-web/authored-cut/replay.mjs \
  target/web-package-build target/debug/op-host-web-server \
  target/pen-alignment-workspace/authored-cut
```

The same file was also verified through the [native still PNG
route](../r250-native-pen-raster-export.md#integration-and-saved-file-replay).
Neither replay enables SDF in normal saved files, exposes its authoring or
Gallery flow, or verifies Play, motion export, other platforms or arbitrary
GLSL.
