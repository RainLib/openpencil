# R219 · Pen Shader coverage and implicit object input

The R218 gallery displayed every card, but many source programs could
not actually be applied. This audit fetched all **102 distinct GLSL
programs and 75 example JSON objects** named by the staged manifest. A
native replay exercised each of the **375 tiles** through the same
translator, input validation, real Skia compiler and authoring commit
that the product uses. The vendored CanvasKit compiler independently
checked the same translated programs. The capture contains original
public source hashes. Downloaded source, examples and produced design
files are not checked in.

| Metric | R218 | R219 |
| --- | ---: | ---: |
| Programs accepted by both Skia and CanvasKit | 48 / 102 | 48 / 102 |
| Add Shader Fill, returns an authored frame | 138 / 375 | 167 / 375 |
| Apply Shader Effect, returns an authored frame | 138 / 375 | 167 / 375 |
| Use Shader Example, returns editable layers | 113 / 375 | 139 / 375 |

The shader code already compiled for the 29 recovered cards. They used
`@content` on a sampler without an explicit corresponding override.
The loader now resolves that default as previous fills in a Fill and as
the rendered node with its children in an Effect. An explicit source
still wins. Returning an Effect control to its implicit Object setting
removes the override. Unannotated samplers still need an input; SDF is not
silently treated as object colour. Pen's documented Object modes make
the same Fill versus Effect distinction.
[Pen Drawing and editing](https://docs.pen.dev/core-concepts/drawing-and-editing) ·
[Pen .pen Format](https://docs.pen.dev/for-developers/the-pen-format).

## Actual canvas and saved-file evidence

- Signed-out Pen, dark theme at 1298 × 900 CSS and DPR 2, applied Brush
  Impasto to a synthetic rectangle. Its real Effects row showed the
  original filename and 49/63 interior samples changed. Use Shader Example
  then inserted the 512 × 288 Shader-only example. Only reviewed static
  asset responses were admitted after boot. Pen's internal intermediate
  textures were not captured in this browser replay.
- OpenPencil, 1298 × 900 and 820 × 760 CSS at DPR 2, used the exact same
  original Brush Impasto program. The orange base and blue child are
  separate editable nodes. Fill changed 30/30 base samples and 0/30
  child samples; Effect changed 30/30 base and 28/30 child samples.
  The disjoint purple background sample stayed RGB `[116,49,178]`.
- Both Browser lanes passed an Undo for each operation, real File menu
  Save 200, and a new session that rendered the saved Effect with no
  official-source request. Both saved the same bytes. The native headless
  Skia export denied network access and changed 30/30 base and 28/30
  child samples using that saved file. Use Example also inserted the
  original 512 × 288 artifact as editable layers on both Web widths.

[Fill before child composition](wide-content-fill.png) ·
[Whole-layer Effect at compact width](compact-content-effect.png) ·
[Pen reference](pen-content-effect.png) ·
[Native Skia output](native-content-effect.png) ·
[Coverage and runtime receipt](coverage.jsonl).

The unchanged release check passed at **6,229,804 gzip bytes** with zero
`env.*` imports. The build used the existing `target` and exact package
staging directory. The R218 ASCII Echo authoring flow also replayed on
this binary. See the receipt for its digest.

The [4336 loopback preview](http://127.0.0.1:4336/?locale=zh-CN) serves this
exact package with its rebuilt server. The existing Tube document was
unchanged, and the restored gallery, AV1 hero, Components and Libraries
passed a read-only live smoke. Try **Goodies → Shaders → Brush Impasto**
on a filled shape to see the new object input. It needs content to sample.

## Remaining gaps

In the captured release, 45 distinct programs need the `@sdf` field that
the adapter does not provide, five need vector-valued definitions, and
four others reject sampling operations such as `textureSize`. A further
38 tiles have unimplemented companion bitmap transport. Those groups
overlap at tile level. Several official examples also require a broader
node, effect, or image import vocabulary. The table records **successful
native authoring transactions**, not per-pixel parity of every output.
The actual Web and native pixel results above cover Brush Impasto, and
the Pen screenshot is an independent synthetic witness, not a paired
pixel diff for the same artwork. Physical desktop interaction is separate.

## Reproduce

```sh
node docs/testing/r219-shader-coverage/fetch.mjs "$CAPTURE"
OPENPENCIL_CATALOG_AUDIT_SRC="$CAPTURE" OPENPENCIL_CATALOG_AUDIT_OUT="$OUT/audit" \
  bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop r219_catalogue_coverage -- --ignored
node docs/testing/r219-shader-coverage/canvaskit.mjs "$OUT/audit"
node docs/testing/r219-shader-coverage/reference.mjs "$CAPTURE" "$OUT/reference" wide
bash tools/check-wasm-bundle.sh
node docs/testing/r219-shader-coverage/product.mjs "$OUT/web" "$PKG" "$WEB_SERVER" "$CAPTURE"
node docs/testing/r219-shader-coverage/native.mjs "$OUT/native" "$DESKTOP" \
  "$OUT/web/content-fixture.op" "$OUT/web/wide-saved.op"
```
