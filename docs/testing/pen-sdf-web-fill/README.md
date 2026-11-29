# CanvasKit generated Pen Fill

This is the Web host for the R240 paint-only port (`52634cc0a`). It reuses
the R236 detached compatible capture (`7527e2184`), the shared R224 kernel
descriptors, and the R225 F16 materializer. It does not enable generated
shader authoring, normal document projection, Gallery, or subtree effects.

## Target and draw contract

`CanvasKitBackend` installs the R240 port only around mounted design-editor
paint and around each compatible child color target. It keeps the original
camera DPR for the child. A token represents the exact live CanvasKit surface,
canvas and context generation. Parent tokens cannot address a compatible
child. Raster, export, Play, detached coverage and explicit mask targets have
no scope. The JS bridge also rejects masking saveLayers and any color child
inside one, even though `saveLayer` can keep the same Canvas object.

On a non-analytic draw, the Rust callback paints the shared vector/glyph
recipe over transparent, using the plan's exact per-axis map. The bridge
temporarily addresses that canvas and restores the prior target in `finally`.
There is no readback of the field or active scene, no coverage from PreviousFill
ink, no inherited viewport clip, and no output opacity in the detached alpha.
Existing host glyph rasterization still applies when a font uses a browser
text fallback. The analytic lane skips coverage replay entirely.

The materializer returns one signed F16 image tagged like its receiving
surface, with alpha 1. All GeometrySdf children share that image, bound
with the separate field-to-fragment matrix and clamp/linear/no mip. The
ordinary texture binder independently resolves PreviousFill, Backdrop and
resident image handles, including their ordinary extents. The R240-generated
extent is reused. The bridge checks declaration order, reflection and
required children before one draw into the already installed output clip.
Fill alpha and blend apply there. The enclosing stack still composites
its own opacity and blend. Failure returns false without committing a
partial stage. Coverage, field, snapshot and child references release on
all exits. Only compiled effects are cached. Loss and resize invalidate that
cache and prior scopes. This does not recover an abandoned WebGL context
for the whole editor. Opt-in needs a fresh surface after loss.

## Real Chrome WebGL2 fixture

```sh
node docs/testing/r225-web-sdf/check.mjs --generated-fill
```

The runner serves the actual unbundled bridge, vendored CanvasKit and the
R224 SkSL from a disposable loopback origin. It removes its temporary Chrome
profiles and does not contact Pen or use the editor preview. `R225_CHROME`
and `R225_CHROME_ARGS` override the executable and flags, respectively.

The observed run used HeadlessChrome 158, vendored CanvasKit 0.40, and
WebGL2 on ANGLE Metal (Apple M5 Pro). The fixture refuses a raster target.
These are 8-bit output pixels after a GPU consumer samples the signed field,
not raw F16 values. The sign probe encodes R around 0.5 with gain 0.04 and
G/B around 0.5 with gain 0.4.

| Output probe | 1× | 2× |
| --- | --- | --- |
| Negative distance, positive G (left) | 112/229/128/255 | 115/178/128/255 |
| Negative distance, negative G (right) | 102/25/128/255 | 99/77/128/255 |
| Positive inside distance | 194/229/128/255 | 196/178/128/255 |
| Negative B (top) | 112/128/25/255 | 115/128/77/255 |
| Positive B (bottom) | 71/128/229/255 | 69/128/178/255 |
| Mixed shader outside the even-odd hole | 14/32/159/255 | 14/32/159/255 |
| Hole retains the prior layer | 32/32/159/255 | 32/32/159/255 |
| Positive / negative `O` glyph sample counts | 331 / 475 | 323 / 483 |

The mixed case uses a fractional 64.25 × 48.5 shape at 1.25× zoom, two
generated slots, PreviousFill, Backdrop, a resident bitmap, Multiply,
0.75 fill alpha and 0.5 outer alpha. It checks separate field/ordinary
extents and allows ±3 byte values against the composited reference.
The fixture rejects a wrong/stale target, mask targets, missing children,
reordered children, invalid SkSL/uniforms, and throwing replay. Failed
draws leave the destination unchanged and the next ordinary draw reaches
the original target. Resize rejects the prior token. Real WebGL loss during
detached glyph replay rejects the draw and subsequent capability requests.

The original [R225 numeric and lifetime fixture](../r225-web-sdf/README.md)
also passed both GPU DPR lanes. It checks F16 values and allocation rollback,
including actual loss after seed allocation. The ordinary texture pipeline
and shader reflection suites passed all five worker Node tests. In
integration the package probe was narrowed to the actual frame reset,
not the Goodies video frame callback. The exact bridge contract now
includes the new optional Fill port and existing Goodies methods. Ten
contract, texture, and package assertions passed together (one historical
R112 comparison skipped without its comparison artifact).

## Narrow coordinator browser test

Run the `op-host-web` Wasm unit test `pen_generated_fill_editor_painter_on_canvas_kit`
with the `canvaskit` feature and the existing `wasm-bindgen-test-runner`
Chrome setup. It uses an explicit in-memory `ShaderPayload::from_pen_shader`
projection through the real R240 shared editor `paint_node` and the Web
port. At both DPRs it compares no-scope paint with an analytic root rect and a
1.5× zoomed even-odd path in an ordinary nested PreviousFill capture under
node opacity. Capture assertions sample the active compiled Wasm painter's
host canvas. No persisted document, app chrome or authoring gate changes
are needed to run it.

The child covered the JS/WebGL bridge. The coordinator subsequently ran
the Rust browser fixture at integration commit `dc0de9496`. It passed
on HeadlessChrome 158 with ANGLE Metal on Apple M5 Pro. The single
fixture executes both DPR lanes through the **actual compiled shared
editor painter and compatible surfaces**. It uses an explicit scene
projection. It does not assert that the normal editor projects this
effect from saved files or that the Gallery can apply it.

Reproduce with the fixed target. In the first terminal run:

```sh
NO_HEADLESS=1 WASM_BINDGEN_TEST_ADDRESS=127.0.0.1:0 \
  CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
  bash scripts/cargo-local-verify.sh test --locked \
  --target wasm32-unknown-unknown -p op-host-web \
  --no-default-features --features canvaskit --lib \
  pen_generated_fill_editor_painter_on_canvas_kit -- --nocapture
```

In a second terminal, run `node docs/testing/pen-sdf-web-fill/replay-wasm.mjs`
with the printed loopback URL. The helper opens an isolated Chrome,
requires a one-test browser pass and prints the WebGL renderer. Stop the
test server afterward. Other drivers and a restored loss-and-restart are
not covered by these results.

## Optimized package, same-candidate checks

The production gate ran with the existing `target/` and
`target/web-package-build`. It retained the 6,291,456-byte gzip limit and
zero `env.*` imports in both modules. The optimized editor measured
6,213,647 gzip bytes (77,809 bytes of headroom). Figma preparation adds
382,625 Wasm plus 5,147 JS gzip bytes.

- Editor SHA-256 `20d535e894f482926519deeed0ac95ed0432e64a0fb9b11171e7342ce723e7ce`
- Figma companion SHA-256 `fc3576cf184cdc6ee66a11f7fda5fc8c8e19ff186b870d54c28ba048470b345f`

The packaged editor mounted before the held Figma companion was released.
The same bytes passed actual browser component placement, overrides,
save and cold open at 1280 × 1130, DPR 2 and 40% zoom. They also passed
the two-width linked-library and prototype replays including A → B → A
after a cold reopen. The trusted release replays exercise ordinary
editor behavior. The explicit generated shader fixture above is still
the only new Fill product-painter witness. No regular shader authoring,
Play, or export gate was opened. Both served Wasm hashes and the Tube
file on stable port 4336 were also checked and remain unchanged.
