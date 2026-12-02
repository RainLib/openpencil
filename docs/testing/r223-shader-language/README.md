# R223 · Pen sampler dimensions and literal vectors

The R219 coverage matrix isolated two compiler failures that did not
need the new SDF producer. Pen programs use literal `vecN` defines and
`textureSize(sampler, 0)`. The translator now expands bounded scalar and
vector literals through the normal lexer/type lowering. It does not
execute function-like or arbitrary preprocessor expressions.

Size queries return an integer pair. For a bitmap, both hosts bind the
actual decoded width and height. For a source/backdrop capture, they bind
the shader's logical domain at the capture's texel density, not the size
of the pooled render surface. No sizing value is serialized. Only the
literal base level of a named 2D sampler is supported. This matches the
base-level meaning in [GLSL ES §8.9](https://registry.khronos.org/OpenGL/specs/es/3.0/GLSL_ES_Specification_3.00.pdf).

The R222 renderer evidence also showed a transparent 1 × 1 child for an
unbound image sampler. Glass Marbles and Marble Sphere deliberately leave
their Environment Map unspecified. An empty input now supplies the same
paint-only child without an authored URL or network request. A nonempty
reference is still resolved normally, and the catalogue still refuses
unimplemented companion bitmap transport. This does not alias SDF to
colour or accept a placeholder distance field.
[Pinned Pen renderer evidence](../pen-sdf-reference-r222.md).

| Same manifest and original bytes | R219 | Vector literals alone | R223 |
| --- | ---: | ---: | ---: |
| Programs compiled by both Skia and CanvasKit | 48/102 | 53/102 | 57/102 |
| Cards that successfully author Fill or Effect | 167/375 | 167/375 | 178/375 |
| Cards that successfully insert an editable example | 139/375 | 139/375 | 150/375 |

Four more programs compiled after base-level queries. The new authoring
transactions cover Glass Marbles, Marble Sphere and one Film Leak variant.
Counts are per-card native authoring receipts, not pixel claims for all
those objects. The remaining 45 rejected programs need SDF.

## Real rendering and save

The optimized browser at 1298 × 900 and 820 × 760 CSS, DPR 2, rendered a
probe that returns `RGB[144,202,63]` only when it receives the actual
opaque 7 × 3 bitmap and the clear 1 × 1 child, both with correct sizes.
Each viewport had 646 positive raster samples. A direct CanvasKit test
also checked a 25 × 13 shader rect at DPR 2 and zoom 2 within a larger
captured surface. It reported 50 × 26, not the backing surface size.

At both widths a trusted click sampled the unmodified public Glass
Marbles fragment from the gallery. It added a real Effect and painted
1,983 of 2,010 and 1,915 of 1,942 samples differently from the old flat
fill. File menu Save returned 200. A cold browser reopened the same
source without any Pen request and re-rendered the extent probe. The
original 512 × 288 example was also inserted as editable artwork. Native
Skia rendered the same saved file with network denied, matched the exact
extent probe RGB, and painted the marble layer with 3,391 sampled tones.

[Compact live Glass Marbles](compact-marbles-on-canvas.png) ·
[Actual bitmap-size witness](wide-measured-extent.png) ·
[Native saved-file effect](native-marbles.png) ·
[Receipt](receipt.json).

The unchanged package gate measured 6,230,175 compressed bytes and
zero `env.*` imports, using the existing build and staging directories.

```sh
OPENPENCIL_CATALOG_AUDIT_SRC="$CAPTURE" OPENPENCIL_CATALOG_AUDIT_OUT="$OUT/audit" \
  bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop r219_catalogue_coverage -- --ignored
node docs/testing/r219-shader-coverage/canvaskit.mjs "$OUT/audit"
node --test crates/op-host-web/tests/op_ck_texture_pipeline.test.mjs \
  crates/op-host-web/tests/op_ck_bridge_shader.test.mjs
bash tools/check-wasm-bundle.sh
node docs/testing/r223-shader-language/replay.mjs "$OUT/web" "$PKG" "$WEB_SERVER" "$CAPTURE" "$DESKTOP"
```
