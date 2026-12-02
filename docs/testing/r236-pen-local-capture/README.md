# R236 · Full local Pen effect capture

`FragmentDomain` separates the shader's unpadded node dimensions from its
output and sampling rectangle. The full visual crop can extend to negative
local coordinates. `ContentCapture` caps its 2048-pixel longest side before
rounding. It maps the painter's pre-root-transform coordinates to a detached
surface with a uniform scale. `FieldBinding` then bases the alpha field on
the actual capture width, caps it separately at 1024, and supplies an exact
per-axis child transform and a virtual `textureSize`. The SkSL adapter owns
the sole Y-axis conversion. The detached target does not inherit the camera,
view clip, backdrop, or root composition opacity.

The native and CanvasKit host helpers capture real paint on the active
backend, never by reading the visible device pixels back. They keep the
compatible color space and reject invalid dimensions. Native also binds a
`FieldBinding` through the raw clamp/linear F16 child and rejects a mismatched
tile. No new document fields or preview assets are involved.

## Measured effect consumer

The test logical extent is 64 × 48 with an 80 × 60 visual crop at (−11, −7).
On the original native GLSL probe, `@resolution` remains 64 × 48 and the
virtual field size at 2× is 128 × 96. It compiled through the R229 adapter
and drew with the existing native ordered-child binder. The CanvasKit
hardware witness uses a separate SkSL consumer to check the same source and
field mapping at 1× and 2×, independently of the browser editor bridge.

Both consumers paint over the visual region. Their RGB channels separately
show inside/positive distance, pre-effect Object alpha, and the field's
constant alpha. A child at local x = −5 actually appears outside the logical
node. A different child at 25% opacity remains visible to the Object sampler
but is outside the signed field. The active parent has a tiny clip and a
different translated, rotated canvas. It stays unchanged.

| Local pixel | Native expected, ±1 | Chrome GPU at 1× and 2× |
| --- | --- | --- |
| (12, 22), opaque | 255 / 255 / 255 / 255 | 255 / 255 / 255 / 255 |
| (49, 12), 75% | 255 / 191 / 255 / 255 | 255 / 191 / 255 / 255 |
| (49, 36), 25% | 0 / 64 / 255 / 255 | 0 / 64 / 255 / 255 |
| (−5, 27), overflow child | 255 / 217 / 255 / 255 | 255 / 217 / 255 / 255 |
| (37, 27), transparent | 0 / 0 / 255 / 255 | 0 / 0 / 255 / 255 |

Native passed all nine shared SDF/coordinate tests and seven raster tests
in the native SDF module. Chrome used WebGL2 through ANGLE Metal on Apple
M5 Pro, not a raster fallback. See [pixels and backend](receipt.json).

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib pen_sdf
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib frame_pen_sdf
node docs/testing/r225-web-sdf/check.mjs
```

This is a real producer/binder witness with synthetic paint, not a rendered
editor node or a new Gallery capability. The product route still needs the
correct geometry-only fill producer, pre-effect scene cut, and generated child
dispatch from the loader. Mapping ordinary Source/Backdrop, cache invalidation
and compound paths will be verified there before enabling authoring.
