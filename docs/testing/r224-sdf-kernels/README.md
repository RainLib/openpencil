# R224 shared Pen SDF kernels

`op_editor_ui::pen_sdf` now exports two field producers. Use
`Geometry::prepare` and `ANALYTIC` for unclipped rects, uniformly rounded
rects with circular corners, and ovals. Use the alpha pipeline for other
vector geometry and for the pre-effect subtree capture. The Rust
`alpha_field` function is a packed-Alpha8 raster oracle/fallback. The
shader source is OpenPencil code derived from the measured contract, not
extracted Pen code. [R222 evidence](../pen-sdf-reference-r222.md)

## Host binding

Construct a `FieldTile` from a full node-local crop in Y-down coordinates
and a requested density in pixels per local unit. Use camera DPR for
vector fills and captured image width / visual width for effects. The
tile owns the 1024 longest-side cap, ceil and validity checks. Analytic
pitch is crop extent / integer tile size, per axis. Alpha distance gain
is the inverse of the capped density **before** ceil. For example
2048×34 at 4× caps the field to 1024×17 at 0.5 pixels per local unit.

- The vector producer receives the path's bounds in the same local basis
  as the crop. Do not fold camera pan, zoom, ancestor transforms or prior
  fill opacity into it. Use geometry alpha for invalid or clipped analytic
  input. For an effect always pass its own pre-effect subtree alpha, not
  the frame's vector bounds, backdrop or final composite.
- On the existing active backend create compatible **RGBA_F16** surfaces,
  not normalized F16 or RGBA8. All scratch and final field images are
  opaque data. Use `Src`, no filter on the paint, and a full-tile draw
  with identity matrix and no inherited clip. SkSL entry coordinates are
  already `(x+0.5,y+0.5)`. Do not add another half texel or flip Y in
  the raw stage. Use the same working color space for the surfaces and
  their consumers so no color-space conversion is applied to the data.
- For an alpha pass, bind a child whose coordinate space is **field texels**.
  If a coverage image of size `C` covers the same full local crop, use
  image-to-field scale `T/C` with no translation, where `T` is tile size.
  Sample coverage linearly, with mips on the incoming capture when available
  for downsampling. Use the same coverage mapping at seed and distance.
  Outside-crop neighbors become zero in the seed kernel. Scratch images
  use identity + Clamp + Nearest + no mips. Do not interpret their RGB.
- Alternate two F16 surfaces. Bind one surface's snapshot and write the
  other. Keep coverage until the distance pass finishes. Reuse compiled
  RuntimeEffects and release temporary shaders/images after each pass.
  This sequence needs no readback on the GPU. Bind the final texture via the
  existing texture path with **Clamp + Linear + no mips**. For a point in
  the node-local Y-down basis, its image coordinate is
  `(localPoint - crop.origin) * T / crop.size`. The caller owns fragment
  extent, `@resolution`, the one conversion from GLSL Y-up, and caching.

The constants carry the SkSL plus named scalar arities and positional child
names. CanvasKit can pass the flat uniforms directly.
`Kernel::named_uniforms` adapts the same values to the native named binder.

| Kernel | Flat f32 uniforms in order | Child order | Output |
| --- | --- | --- | --- |
| `ANALYTIC` | center relative to crop (2), half-size (2), local pitch (2), radius, oval flag | None | Final field |
| `SEED` | tile width, height (`seed_uniforms`) | coverage | Coordinates, including subpixel bits |
| `JUMP` | one float step per `jump_steps()` | seeds | Nearest candidate coordinates |
| `DISTANCE` | 1 / capped density, tile diagonal in local units (`distance_uniforms`) | seeds, coverage | Signed distance in R |
| `GAUSSIAN` | (1,0) then (0,1), two passes (`GAUSSIAN_AXES`) | distanceLayer | Blurred distance in R |
| `SCHARR` | None | distanceLayer | Final field |

At a strict crossing of 0.5, interpolate between adjacent alpha samples and
average crossing offsets at each seed. Coverage `>=0.5` is positive
(`>=128` for Alpha8). The coordinate format stores integer X and Y in R and
G and combines the two 5-bit fractions in B, exactly representable in F16.
An R of −1 is the missing-seed sentinel. Jump steps start at the highest
power of two at or below the max side and descend to one. The two
normalized Gaussian passes use σ=3 texels and radius 9. Scharr stores
X-right and **Y-up** derivatives per texel, without normalizing. Final
channels are signed distance, dX, dY, 1. Coverage is never in final alpha.

The alpha pipeline uses bounded jump flooding and intermediate F16, not an
exact continuous distance transform. The Rust fallback stores f32 between
passes and returns `Vec<[f32; 4]>` for inspection or conversion to F16.
Blank masks use a finite negative tile-diagonal distance and zero
derivatives here, not a claim about Pen's blank-mask pixels. Extremely
eccentric, ill-conditioned or unrepresentable analytic shapes are declined
so the caller can use alpha. A rejected tile or failed F16 allocation should
leave the prior pixels intact.

## Verification

```sh
node docs/testing/r224-sdf-kernels/check.mjs
sdf_check=$(mktemp -d)
rustc --edition=2021 --test crates/op-editor-ui/src/pen_sdf.rs -D warnings -o "$sdf_check/sdf-unit"
"$sdf_check/sdf-unit"
rm -r -- "$sdf_check"
```

The Node check compiles all six shared kernels with the **vendored
CanvasKit RuntimeEffect**, executes the real F16 passes on raster surfaces
and compares raw half pixels with [sampled R222 values](witness.json).
It also checks RGB independence, the source-to-field scale, a negative
analytic crop origin, axes after ceil, circle/ellipse axes and off-axis
points, empty coverage and exact seed representation at x=1024.
Five standalone Rust tests and four existing CanvasKit bridge tests also
passed. No Cargo target or build was needed.

| Replay | R222 sample points | Worst absolute error R / G / B / A |
| --- | ---: | --- |
| Rectangle at 1× and 2× | 8 + 1 | 0 / 0 / 0 / 0 |
| Alpha at 1× | 12 | 0.03125 / 0.00244140625 / 0.0009765625 / 0 |
| Alpha at 2× | 1 | 0.0001220703125 / 0.000244140625 / 0 / 0 |
| +0.25 local-unit AA edge | 1 | 0.0078125 / 0.0009765625 / 0 / 0 |
| Vector difference-clip hole | 1 | 0.001953125 / 0.0001220703125 / 0 / 0 |

The 1× alpha/fractional/hole assertions allow (0.05, 0.01, 0.01, 0) and the
2× alpha assertion allows (0.002, 0.002, 0.002, 0). The measured 1× alpha
tile SHA-256 on Node v26.13.0 was
`baf6b090e52e752c6596db5d17e26aa56f36b880d7251e40e764032a388218f5`.
The hole center was −3.171875 and at 2× the sampled effect tuple was
`(0.2498779296875, 0.499755859375, 0, 1)`.

This shows actual CanvasKit **raster** transport and execution of the
production shader constants, not integrated WebGL/Skia editor execution.
GPU F16 renderability and color handling, real subtree/clip wiring, shader
extent binding, large-mask performance and corpus parity remain for
integration. No app host, preview or vendor pointer changed here.
