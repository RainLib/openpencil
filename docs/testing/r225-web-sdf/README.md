# R225 CanvasKit F16 materializer

`createPenSdfMaterializer` in
[`op_ck_pen_sdf.js`](../../../crates/op-host-web/src/op_ck_pen_sdf.js)
executes the [R224 kernels](../r224-sdf-kernels/README.md) on the active
CanvasKit backend. It does not own layout, subtree capture, fragment
coordinates, texture cache or bundle integration.

## Bridge contract

Create one materializer per CanvasKit session with descriptors named
`analytic`, `seed`, `jump`, `distance`, `gaussian`, and `scharr`. Serialize
each R224 `Kernel` as `{source, uniformFloats, children}`. The values come
from `Kernel::source`, `Kernel::uniform_floats()` and `Kernel::children`,
respectively. The helper checks the positional layout and snapshots the
source strings. It caches the compiled effects, not field images.

```js
const sdf = createPenSdfMaterializer(CK, kernels);
const geometryImage = sdf.materialize(activeSurface, {
  width, height, analytic: preparedUniforms,
  isContextLost: () => gl.isContextLost(),
});
const effectImage = sdf.materialize(activeSurface, {
  width, height, coverage: { image: capture, distanceUniforms, mipmapped: true },
  isContextLost: () => gl.isContextLost(),
});
```

- Width/height are the field's integer texel dimensions from `FieldTile`,
  bounded to 1–1024 per axis. Pass exactly one producer.
  `preparedUniforms` is `AnalyticField::uniforms()` and
  `distanceUniforms` is `FieldTile::distance_uniforms()`.
- The borrowed coverage image must span the **full local crop** at the
  appropriate capture cut and belong to the active backend. Its shader
  sees scale `fieldSize / captureSize` as the image-to-field transform.
  Only alpha affects the field. Set `mipmapped` only for a capture that has
  mipmaps. When it is minified, first use an on-context image draw into one
  tile-size coverage snapshot, then give both alpha-sampling stages the
  exact same center samples with no further mip selection.
- The fast path needs one compatible F16 surface. The alpha path alternates
  two, plus at most one compatible coverage target for the mip prepass.
  Each target is at most 1024×1024 RGBA_F16. The helper uses the active
  surface's color space, an identity draw, `Src` and paint alpha 1.
  Field alpha is always 1. There is no production readback or color
  transfer, and no silent fallback from WebGL to raster or from F16 to RGBA8.
- Success returns an **owned** `SkImage` snapshot. Bind it through the
  existing Clamp/Linear/no-mip sampler path using the caller's crop
  transform, and `delete()` it when no longer needed. The helper releases
  scratch surfaces, intermediate images, paints and child shaders.
  `dispose()` is idempotent and releases the compiled effects without
  deleting returned images.
- Failure returns `null` without modifying the active canvas or consuming
  its coverage image. A WebGL request must supply an `isContextLost`
  predicate for the same context. An explicitly supplied raster active
  surface does not need this predicate. On context restore, drop the
  caller's old field images and create a new materializer with the new
  surface and guard. A non-null result is not a guarantee against an
  asynchronous GPU failure after the call returns.

## Disposable Chrome proof

```sh
node docs/testing/r225-web-sdf/check.mjs
```

The runner starts one headless Chrome profile per DPR against an ephemeral
loopback server, serves only the fixture and its assets, and removes the
profiles on exit. It never needs the editor preview or a Pen session.
The script accepts `R225_CHROME` for a different Chrome executable and
`R225_CHROME_ARGS` as a JSON array of additional flags. Without a GPU-backed
CanvasKit target it fails the WebGL assertion instead of counting raster
execution as GPU evidence.

Measured in Google Chrome `158.0.8127.37`, CanvasKit `0.40.0`
(`canvaskit.wasm` SHA-256
`2abfa191f92f0aee6e0c8e3ff9612294a7721a40761216867c1c059e7993c9d3`).
Chrome reported **WebGL 2, ANGLE Metal, Apple M5 Pro** with
`EXT_color_buffer_float` in both lanes. The active surface and every normal
F16 allocation reported GPU-backed. The fixture compares only readbacks
from the real helper with the signed [R222 witness](../r224-sdf-kernels/witness.json).

| Probe | Points | Worst absolute error R / G / B / A |
| --- | ---: | --- |
| Analytic, 1× and 2× | 8 + 1 | 0 / 0 / 0 / 0 |
| Alpha, 1× | 12 | 0.03125 / 0.00244140625 / 0.00146484375 / 0 |
| Alpha, 2× | 1 | 0.0001220703125 / 0.000244140625 / 0 / 0 |
| Fractional edge, 1× | 1 | 0.0078125 / 0.0009765625 / 0 / 0 |
| Difference-clip hole, 1× | 1 | 0.001953125 / 0.0001220703125 / 0 / 0 |
| 2× capture → 1×, linear and normalized mip | 12 each | 0.03125 / 0.00244140625 / 0.00146484375 / 0 |

The test asserts positive and negative values for both derivative channels
and negative outside distance at both DPRs. Its actual WebGL consumer reads
`(-5.5,1,0,1)` under clamp at 1× and `(-5.75,0.5,0,1)` at 2×.
The two edge samples linearly cross zero without changing derivative sign.
The owned image remained usable after disposing the materializer.

Directly enabling mip sampling on the RuntimeEffect child in an
intermediate experiment produced maximum distance error **2.2724609375**
on the same 2× → 1× case. Using a separate Skia image draw for that
resample restored the 1× tolerance. This observes a difference on the
tested WebGL stack, not the underlying driver/compiler cause.

The failure checks inject a null second allocation, a null mip allocation,
an exception, an RGBA8 downgrade and a raster downgrade. The fixture also
induces real `WEBGL_lose_context` after seed creation and checks both F16
surfaces and the seed snapshot are released. A later request allocates
nothing. The monitored 1×/2× runs release 18/7 GPU surfaces, 64/16 snapshots
(including caller releases), and six cached effects per session. The
destination pixel is unchanged. An explicitly requested raster fallback
also runs, but is not counted as GPU evidence.

This validates the isolated materializer on this Chrome/ANGLE/Metal/GPU
combination. Oval and round-rect numeric checks are still the R224 raster
witness. Other GPU drivers, WebGL 1, restored-context editor wiring,
large-tile performance and native Skia are unverified. No Cargo build,
preview, vendor pointer or existing bridge/plumbing changed here.
