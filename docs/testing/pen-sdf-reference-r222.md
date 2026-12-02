# R222 — Pen Shader `@sdf` reference and OpenPencil landing seam

Pen binds a signed, four-channel **data** texture. `R` is distance in node-local
units, positive inside. `G/B` are derivatives of `R` per field texel in the
fragment's X-right/Y-up basis, pointing inward at an ordinary edge.
`A` is 1, not source coverage. A fill measures
its **vector path**, even without ink underneath. An effect measures the
**composited alpha of the target subtree at the shader cut**, not the frame's
rectangular outline or the scene behind it. These are two different producers
for the same sampler contract.

## Evidence and replay

This used anonymous GETs of public static files, inert REA analysis, and a
synthetic local Node/CanvasKit probe. No Pen editor bootstrap ran. No account,
user document or preview was used. Findings are pinned to these bytes. R219's 102 programs,
375 tiles and 45 pre-compiler `@sdf` rejections are the input baseline, not a
new compile or catalogue count in R222.

| Public artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| [Renderer chunk 2706](https://app.pen.dev/_next/static/chunks/2706-aec131992ef8fa80.js) | 3,508,333 | `bcd77ac45c3bd2f5ad4e6c827e231c76576af2674fe75f004973435c32563bbe` |
| [Catalogue chunk 8821](https://app.pen.dev/_next/static/chunks/8821.8d2ef84e9bf8b659.js) | 1,713,190 | `f3581a082518be4cda970bab1c5c362fd095cc6dad25555ab8c27af034c7adb5` |
| [Wireframe Measure](https://app.pen.dev/goodies/shader-library/assets/wireframe-measure.glsl) | 15,728 | `b0a6e185e1a24d304f06927f507c9152a76668583ee5d6328d6045fb9f701827` |
| [Chrome](https://app.pen.dev/goodies/shader-library/assets/chrome.glsl) | 9,728 | `a04b174a592026ffb409b2155fb464651158849626e3fc9b789fa20c17b3369d` |
| [Chrome Studio](https://app.pen.dev/goodies/shader-library/assets/chrome-studio.glsl) | 9,951 | `892409b0f7a313dce975765bad1d0f33c38c7fc96aa29e5539875f02dfa743d5` |
| [Liquid Ramp](https://app.pen.dev/goodies/shader-library/assets/liquid-ramp.glsl) | 4,319 | `c4360c304c3840bb59959c9622c0e1d765a0b9ccdbb47b7e18e0b4573142a3ed` |

The public editor shell's lazy chunk map leads to 2706 and 8821. Catalogue module
`33823` names the four consumers. Its public web asset resolver uses the root
path. REA 6.8 retained parent
`ev_a6d33e8efaa2689e47dbdccf7cd04272a2d535da5aca0c07a321c362ac342663`
and module view
`ev_50ad5ee52810c3d05ea703e72339871e12c85521b1d4c3a8516430a2e03f1c03`
identify Webpack module `94177` in 2706. The broader graph is partial
(bounded semantic retention and an unrelated 5050 chunk hit its analyzer heap
ceiling). The following ranges are direct reads of module 94177, not inferred
call-graph edges. Offsets are zero-based UTF-8 bytes, end-exclusive where given.

| Offset in 2706 | What to inspect |
| --- | --- |
| `1,469,960–1,471,696` | `c7` child shader and fragment matrices, optional texture-size uniforms |
| `1,480,204`, `1,641,840`, `1,652,218` | GLSL directive parsing (main and worker) and final bind-time `@sdf` kind |
| `2,089,295–2,091,203` | `fB` content capture/cache and `fN` capture dimensions |
| `2,098,478–2,101,347` | `fY` path/image SDF caches, equality, generation keys and release |
| `2,227,283–2,242,025` | `yH` generator, `yX` AA path raster, `yK` F16 upload, `yJ` tile size, `yZ` area selection |
| `2,254,194–2,257,384` | `makeNodeShader` and `renderShaderEffect` binding, scale, crop and output rect |
| `2,261,318`, `2,268,463`, `748,087` nearby | `contentJob`, `wb` capture replay and node render/stop rules |

Replay with Node 24+ from the repository root. The probe checks the full chunk
hash before evaluating only the bounded generator/sizing/binding routines, never
the whole app. It uses the vendored CanvasKit raster surfaces to draw synthetic
input alpha and read the F16 field. It adapts Pen-only JS API signatures and
instruments binding against synthetic bounds. No downloaded bytes are committed.

```sh
sdf_tmp=$(mktemp -d)
curl -q -fsS https://app.pen.dev/_next/static/chunks/2706-aec131992ef8fa80.js -o "$sdf_tmp/2706.js"
node docs/testing/pen-sdf-reference-r222.mjs "$sdf_tmp/2706.js"
node --test crates/op-host-web/tests/op_ck_texture_pipeline.test.mjs crates/op-host-web/tests/op_ck_bridge_shader.test.mjs
```

The replay passed on Node v26.13.0 with CanvasKit from base `668a85258`.
The sampled JSON SHA-256 was
`7843cfe0059ec14ea45e8938d351a7856aed2c27bde8c89baa786fbc5845c11b`.
All four existing CanvasKit tests in the command passed.

### Measured in the local probe

The fill is the rectangle `[6,8]–[30,37]` in a 64×48 logical tile. The effect
fixture draws that rectangle plus a separate 75% top-right block and 25%
bottom-right block. Samples are zero-based tile indices, top-left origin. The
texel centers are at index + 0.5 at 1×. Values below are rounded to four digits.

| Texel | Fill `R,G,B,A` | Effect `R,G,B,A` |
| --- | --- | --- |
| (5,22), just left | `−0.5, 1, 0, 1` | `−0.4473, 0.9512, 0, 1` |
| (6,22), just inside | `0.5, 1, 0, 1` | `0.5205, 0.9761, 0, 1` |
| (10,22), further inside | `4.5, 1, 0, 1` | `4.4727, 0.9741, 0, 1` |
| (30,22), just right | `−0.5, −1, 0, 1` | `−0.4500, −0.9507, 0.0122, 1` |
| (18,6) and (18,39) | `B=−1`, `B=+1` | `B=−0.9756`, `B=+0.9961` |
| (49,12), 75% block | `−19.5, −1, 0, 1` | `4.0039, 0, 0.1125, 1` |
| (49,36), 25% block | `−19.5, −1, 0, 1` | `−16.8438, −0.3210, 0.7188, 1` |

- At 2× the analytic sample at (20,44) is `(4.25, 0.5, 0, 1)`. The effect
  at (12,44) is `(0.25, 0.5, 0, 1)`. `R` follows local position, not
  doubled physical pixels. The derivative per texel halves.
- Changing all ink from black to red left every effect sample identical.
  Shifting the left edge by +0.25 reduced the (6,22) effect sample from
  `0.5205078125` to `0.356201171875`. A vector difference clip put the center
  of the cutout at `R=−3.173828125` through the same shipped alpha fallback.
- An actual vendored CanvasKit child shader sampled signed F16 with linear
  filtering and clamp. It decoded `R=−5.5` outside the texture's left edge
  (clamped), `R=0` halfway between opposite-sign texels, `G=−1` at the
  right edge, and `R=4.5` inside. The probe encodes values only after sampling.
  This is a raster transport witness, not a production WebGL or native GPU test.

## Shipped behavior beyond the probe

**Binding and encoding.** The directive takes no arguments and requires
`sampler2D`. It is a separate automatic kind, not an Image/Object/Background
override, and rejects `@default`, `@mipmap`, numeric range and `@color`.
It binds `Clamp` + linear sampling + no mipmaps. Analytic rect/circular-corner
rrect/oval paths without a clip bypass alpha raster and compute distance
directly at logical texel centers. The analytic derivative is scaled by logical
units per texel on each axis. The general field is signed, unnormalized
`RGBA_F16`, with no 0.5 bias, gain constant or gradient normalization. Pen
uses linear staging and an sRGB reinterpretation for the GPU F16 result, not
an sRGB transfer on the field values.

**AA and hierarchy.** Shape/frame/text fill call sites register their own path
and pass it to the fill renderer. Neither ink, lower fills, ancestors nor
descendants enter that path measurement. Stroke-fill call sites use stroke
geometry and may apply an inside/outside path clip. For other or clipped paths,
Pen draws opaque white into transparent AA Alpha8 at the field size. For
effects it resamples the pre-shader content image's alpha (linear sampling
with mipmaps requested for this *input*). Both alpha routes
seed subpixel edges by interpolation across four-neighbor `0.5` crossings,
jump-flood nearest seeds, assign sign from coverage at the center, convert
texel distances by dividing by field scale, blur distance with σ=3 field
texels, and take a signed 3×3 Scharr derivative (X-right, Y-up). The GPU code
packs seed coordinates with 5 fractional bits, uses R16 float distance staging
and an RGBA F16 final target. The software code uses float working arrays,
integer Alpha8 threshold `>=128`, a radius-9 separable blur and edge clamp.
Blur changes the field near narrow features. It is not a strict mathematical
distance everywhere or an AA opacity channel.

**Effect cut.** `getContent` replays the node alone over transparent with the
inverse of its world matrix, then offsets by the visual bounds origin.
It includes actual stroke/fills and rendered descendants, respecting their
clipping/visibility. The root's own composition opacity is bypassed for this
capture, then used by the outer render. It does not sample the backdrop.
`renderShaderEffect` scans backward for the last enabled loaded shader, then
captures with a stop-before binding. A capture at an earlier cut can resolve
an earlier shader, never the current one. When no earlier shader is selected
the ordinary content/blur/shadow path runs. This is not evidence that Pen
applies every ordinary effect in generic list-prefix order. Output is drawn
over the **visual rect**, not masked again to the node's fill path. Ancestor
clipping still applies at composition.

**Scale and crop.** For a positive `W,H`, a requested scale `s` becomes
`min(s, 1024/max(W,H))` for the SDF. Dimensions are ceiled. Fill requests use
camera pixel ratio even though `makeNodeShader` receives a separate render
scale. Effect content capture first caps its longest side at 2048, using
the supplied render scale outside interactive modes. Canvas/Backdrop start at
canvas DPR and halve it while greater than `2 × zoom × DPR`. The effect SDF
then uses capture width / visual width as its input scale before its own cap.
Moving/rotating the node positions the result through the canvas transform.
Distance is **not** in global/world or device pixel units after those
transforms. The analytic branch uses exact `W/tileWidth,H/tileHeight` to
place texel centers after rounding.

Let `L` be the node logical rect, `V` the sampled visual rect (equal to
`L` for a fill), `Δ = V.min − L.min`, and `T` the field pixel dimensions.
The binding maps image positions `(i,j)` to
`u = (Δx + i*Vw/Tw)/Lw` and `v = 1 − (Δy + j*Vh/Th)/Lh`.
The wrapper flips fragment Y on `Lh` and supplies a virtual texture size of
`round(T * L.size / V.size)` when reflected. Instrumented example, `L` is
64×48, `V` is 80×60 with offset (−11,−7), and a 160×120 child yields
virtual size 128×96 and output rect `[−11,−7]–[69,53]`. The pinned binder
writes `@resolution = (64,48)` for both fill and effect. The format docs
describe a visual-bounds resolution for effects, so this discrepancy is
version-pinned, not a universal file-format assumption.
[Pen drawing guide](https://docs.pen.dev/core-concepts/drawing-and-editing#try-a-shader-from-goodies)
[Pen format reference](https://docs.pen.dev/for-developers/the-pen-format)

**Lifecycle.** Geometry keys include path generation, fill rule, dimensions,
camera DPR and optional clip generation/rule/op. Equal paths/specs can share
an owned F16 field. Removing a registration or the last owning node releases
it. Effect fields key off the pre-shader image's unique ID. Its content cache
is per node/property/index/role, invalidated by capture dimensions,
descendant-content generation or binding damage (later captures) and cleared on
node removal. Releasing capture also releases its field. PDF/raster-image
renders use temporary images/fields and prefetch records the capture job
without returning a field. A context restore clears caches and destroys GPU
kernels. Time or uniforms of the receiving shader can reraster its output
without regenerating an unchanged field. Its separate interactive output
cache has a 4096-pixel side cap and a 250 ms size settle. Missing images bind
a transparent 1×1 child in Pen. Treat that as its fallback, not valid SDF data.

**Consumer corroboration.** Wireframe Measure lines 185–186, 325–343 and
353–389 combine `R` with local `gl_FragCoord` offsets to trace an edge and
normalize `G/B` for its normal. Chrome lines 290–296 uses positive `R` and
reads `G/B` separately for its bevel. Chrome Studio lines 295–300 and 416
compares the raw distance with a 1.5-unit edge ramp and applies the *other*
`@content` sampler's alpha. Liquid Ramp lines 175–194 likewise reads coverage
from another sampler and offsets field taps by 1.5 local units.

## Proposed OpenPencil seam — no renderer fork

1. **Compiler/scene.** In `op-editor-core/src/pen_glsl.rs`, lower `@sdf` to an
   automatic child slot in declared sampler order, separate from editable
   parameters. In `op-pen-loader/src/pen_glsl_payload.rs` and
   `shader_effects.rs`, carry a generated-SDF variant in the *paint-only*
   child input, not a new persisted URL or uniform value. Keep original Pen
   source and existing fill/effect round trips. The scene child and
   `TextureInput` contracts come from `jian-scene` and `jian-widgets`
   respectively. Extend those runtime contracts, not `jian-ops-schema`.
   Ordinary sampler sources and compatibility diagnostics stay distinct.
2. **Shared capture plan.** In the shared `widgets/texture_paint.rs` path
   supply separate logical fragment basis, field/visual bounds and texture
   crop origin to the backends. Keep `@resolution` and `gl_FragCoord` in
   the logical basis, including the offset on effect pixels, and do the
   Y flip once. Reuse shape/glyph geometry in
   `canvas_viewport_fill_layers.rs` for a geometry-only Alpha8 mask or an
   analytic descriptor, then keep the existing fill clip and blend.
   At the effect cut in `canvas_viewport_paint/node_layers.rs` derive the
   mask from the accumulated source **before** replacement with outer node
   opacity not yet applied. Reuse the current capture only when it is full,
   node-local and at the requested scale. Otherwise replay the same painter
   prefix into a bounded local capture. The existing device-clip intersection
   and viewport/cull rect may limit destination work, but must never crop
   the field or change its logical origin. Keep Pen's shader cut separate
   from existing .op ordered-effect semantics.
3. **Existing backend slots.** Extend `TextureShader`/child transport
   through web `canvaskit/texture.rs` and `op_ck_texture_pipeline.js`,
   and native `backend/frame_texture.rs`. Materialize in their compatible
   offscreens, bind a signed F16 image child with the planned local matrix and
   clamp/linear/no mip. Don't send it through RGBA8 image assets, color
   transforms, or premultiplication with source coverage. This checkout's
   CanvasKit exposes RGBA F16 but not R16 float or a raw image shader API.
   Test an RGBA F16 distance scratch on GPU before relying on it. Share the
   analytic/pass SkSL and a CPU alpha-to-F16 reference for raster/offline
   fallback. Keep GPU passes on-context, with no frame readback. Key the
   owned generated resource by geometry or pre-stage content generation
   and scale. Exclude time and pure placement from the field key, and
   release on invalidation/context loss. On failure leave prior pixels
   intact with the existing diagnostic path rather than substitute Object,
   backdrop or fabricated distance.

### Acceptance checks for the implementation

- Compiler/project tests for valid, malformed and mixed ordinary/SDF
  declarations, slot order and saved sparse values. Run all 102 R219 inputs
  again and classify new/remaining compiler failures separately. Adding an
  SDF child does not imply the other GLSL dialect gaps are solved.
- Replay the numeric fixture on CanvasKit raster/WebGL and native Skia raster/GL
  at 1× and 2×. Check signed/high-range `R`, both gradient signs/magnitudes,
  constant alpha, bilinear crossing, fractional AA, holes/difference clips and
  capped non-square tiles. Use explicit tolerance for the raster alpha route.
- Render an offset frame with a child outside it and toggle clipping. Compare
  fill without a previous fill, effect with translucent children, an earlier
  shader changing coverage, sibling/backdrop isolation, and nonzero root
  opacity. Pan, rotate, zoom, change DPR and clip the viewport without changing
  the oracle points in local units. Check rebuild vs reuse on geometry/child
  edits, time ticks, erase/undo and context loss.
- Run the existing CanvasKit texture-pipeline and reflected-uniform tests,
  native frame texture tests and `op-render-export/src/tests/shader_effects.rs`.
  Raster export already uses the same scene painter through NativeFrameBackend.
  Check one exported frame and a combined SDF/Content consumer so color and
  coverage cannot accidentally be taken from the SDF alpha.

**Still open.** No live signed-out editor or account-dependent control was
exercised. Pen GPU passes, actual browser/driver F16 fidelity, empty/degenerate
and small-mask CPU/GPU edge cases, stroke-space offsets, complex effect-order
edge cases and full catalogue rendering remain unmeasured. The direct formulas,
software pixels and selected official consumers are enough to distinguish the
two inputs and implement against this pinned sampler contract. No shipping
code, builds, targets or preview state changed in this lane.
