# R258 · Affine radial SVG paint, from picker to reopened vector

The Pen guest editor imported the [320 × 204 fixture](complex-paint.svg)
as editable paths at actual 100% zoom. Its Radial inspector exposed both
stops, `#fc5279` and `#2536b1`. The plain ellipse and the rotated ellipse
tracked standalone Chromium. The source's separate focus, however, was not
in the resulting Pen field. OpenPencil's earlier 4336 package had the path
geometry but no paint in any of the three radial lanes.

[Pen canvas](pen-canvas.png) · [Pen Radial inspector](pen-radial-inspector.png) ·
[Standalone source SVG](browser-svg.png) · [Compact reference](reference.json)

## What the fixture distinguishes

| Feature | Standalone SVG | What the Pen import actually did |
| --- | --- | --- |
| Object-bounds radial | Independent x / y radii on a non-square path. | Same field at the tested points, including the far clamps. |
| Local href and gradient transform | Inherited stops, rotated and anisotropically scaled ellipse. | Same transform and editable stops. |
| Off-centre `fx` / `fy` | `(130,46)` reads RGB `[246,81,122]`. | Focus collapses to the centre for this source. The same point reads `[95,61,161]`. |
| CSS class fill | Orange `[221,101,31]` at `(175,115)`. | Same static orange. OpenPencil does not yet read document-local CSS class rules. |
| Source animation | Both SMIL and CSS markers travel +12.5 px at 750 ms and +25 px at 1,500 ms. | All four samples show both markers at their base positions. Do not infer an SVG animation importer from Pen's own Play animations. |
| Inherited dash and local `<use>` | A white gap at `(36,112)` and the purple instance at `(245,108)`. | Continuous stroke and no purple instance in this file. These witnesses do not cover general cap/join or all `<use>` forms. |

The guest replay used a disposable Chrome 158 at 1100 × 760 CSS px, 2× DPR.
The 47 admitted requests were public static GETs, with 15 other requests
blocked. The editor was offline for paint and Inspector measurement. It
did not open an account, personal project or private endpoint. Coordinates
come from two opaque control markers and the recordings compare the
same submitted SVG bytes. Pen describes editable SVG import without
promising source animation. [Pen import documentation](https://docs.pen.dev/core-concepts/import-and-export#images)

## OpenPencil implementation and explicit limits

Local radial definitions use the existing bounded paint-server chain. The
importer folds source coordinates, bounding-box placement, transforms and
`gradientTransform` into an editable `radial_gradient` with a normalized
centre and two radius vectors. There is no image, backdrop capture or custom
shader involved. The absent field keeps older authored circular radial fills
on their existing path. This captures the measured centred Pen semantics
for the focal sample. It does not implement two-circle focal gradients,
spread modes beyond pad, arbitrary CSS or source animation. Native Pen
`.pen` radial geometry is a distinct compatibility path and was not expanded.

CanvasKit and native Skia apply the same local gradient matrix. The vector
writer exports a unit circle under a normalized object-bounding-box matrix
so fitting a translated SVG path does not apply its transform twice.
Reimport accepts the writer's RGB function spelling for path and stop
colours. Actual Chromium reopened the native writer's output offline and
matched all eight Pen RGB samples exactly at 2×. Both initial and vector
round-trip Native Skia samples differed by at most one channel value at
2×. The native regression also covers 1×, canonical save/reopen, and
asserts all three SVG paint servers remain vector. [Native and independent SVG receipt](native-and-vector.json)

## Replay

```sh
out=target/pen-alignment-workspace/r258-svg-complex
node docs/testing/r258-svg-complex/probe.mjs oracle "$out/oracle"
node docs/testing/r258-svg-complex/probe.mjs pen "$out/pen"
node docs/testing/r258-svg-complex/replay-openpencil.mjs \
  target/web-package-build target/debug/op-host-web-server "$out/candidate" "$out/pen/pen.json"
mkdir -p "$out/native"
OPENPENCIL_SVG_AFFINE_CAPTURE="$PWD/$out/native" bash scripts/cargo-local-verify.sh \
  test --locked -p op-render-export --test svg_affine_radial
node docs/testing/r258-svg-complex/reopen-export.mjs "$out/native"
```

The product replay uses the real chooser and a file-bound `.op` in a
disposable loopback server. It selects the radial path, edits an Inspector
stop, checks that the matrix survives that edit, and undoes both the edit
and the import. Redo and Save are real UI actions. Cold reopen starts a
new daemon and browser. The server must be from the same schema revision
as the Wasm. An older daemon does not retain the new geometry field during
canonical live sync. This is not evidence of Pen-matched radial grip or
popover interactions.
