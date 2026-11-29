# R259–R260 · Editable SVG stroke and class paint

OpenPencil now preserves the round-ended `12 / 10` stroke, Bevel join
and the CSS-styled orange/purple path from the unchanged
[R258 SVG](../r258-svg-complex/complex-paint.svg). The same Rust scene
feeds the CanvasKit and native Skia painters. The result is editable
vector geometry, not an SVG image layer.

[Pen crop](../r258-svg-complex/pen-canvas.png) ·
[Pen Stroke controls](pen-stroke-inspector.png) ·
[Pen edit receipt](pen-stroke-controls.json) ·
[Native and independent Chromium receipt](native-and-vector.json)

[OpenPencil Web canvas](web-canvas-2x.png) ·
[Optimized Web, components and Canvas Play receipt](web-receipt.json)

## Which semantics this closes

| Tested operation | Pen guest observation | OpenPencil behavior |
| --- | --- | --- |
| Import the fixture through the picker | Both directly authored and inherited offsets drop to zero. Pen's five orange bands start at `18, 40, 62, 84, 106` CSS px. | The Pen-style picker uses zero phase. Ordinary SVG appearance import retains the source offset, including negative and viewport-percent values. |
| Editably import a painted path | Weight 8, Center, Bevel, Round, Dashed 12/10. | The canonical stroke keeps weight, cap, join, paint and dash values. A canonical conversion regression also covers flat `.pen` `strokeDash` and `strokeLinecap=butt`. This is not a captured signed-in Pen save. |
| Resolve the class `css-paint` | Interior and outline are `#dd651f` and `#6419e6`. | Document-local static rules produce the same independent editable fill and stroke, with width 4. No stylesheet remains in the `.op`. |
| Export and reopen | Pen exported one solid, filled outline with six closed contours for the selected Path. | OpenPencil exports a native SVG dash pattern with cap/join and the phase when appropriate. Independent Chromium loads the output and sees the same paint. The structure is intentionally different. |

The independent Chromium and native exports match both CSS probes
exactly. Native Skia at 1× and 2× and standalone Chromium at 2× agree
with each appropriate phase reference to one output pixel at the sampled
centerline edges. The painted extents include the caps. Each generated
SVG keeps editable vector paths and contains no `<image>`, stylesheet or
animation elements.

Scope limits remain. Pen's documented per-side dash fitting for rectangles and
frames is not modeled by the shared contour pattern. Nonuniform SVG
stroke transforms use the existing geometric-mean scale approximation.
The exact sample's source SMIL and CSS motion are static after import in
both editors. This is separate from native timeline and prototype playback.
[Pen format reference](https://docs.pen.dev/for-developers/the-pen-format) ·
[SVG dashing](https://www.w3.org/TR/SVG2/painting.html#StrokeDashing) ·
[CSS subset](../r260-svg-css/README.md)

## Optimized Web editor

The exact optimized build passed at DPR 1 and 2. At 100%, the five dash
bands match the 2× Pen crop exactly at 2×, and their ends differ by one
CSS pixel at 1×. The orange and purple RGB samples match exactly at both
densities. The real Inspector changed the class fill to `#2981CD` without
changing its purple stroke or width, and one Undo restored the orange.
Radial stop editing, Undo, an undoable import, Redo, Save HTTP 200 and a
new-daemon/browser reopen passed. The physical wheel measured 69.9% / 70.1%
and both static source markers stayed in their base poses.

The same build passed the independent 40% component library, local comment
reload, real document Save and editable copy insertion. Canvas Play at
changed camera zoom passed both densities with the authored Shader cut.
The editor Wasm is 6,259,086 gzip bytes, 32,370 below the original 6 MiB
gate. Both modules had zero `env.*` imports. 4329 and 4336 were not switched.

The Web artwork and real paint edit do not by themselves verify the full
Stroke Inspector. The Dash / Gap, Custom and position menus are tracked
separately from this release receipt.

## Replay

Use the same fixed Rust target and existing package directory.

```sh
out=target/pen-alignment-workspace/r259-native
mkdir -p "$out"
OPENPENCIL_SVG_DASH_CAPTURE="$PWD/$out" bash scripts/cargo-local-verify.sh \
  test --locked -p op-render-export --test svg_dashed_stroke
node docs/testing/r259-svg-stroke/reopen-export.mjs "$out"
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib svg_import
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --lib pen_dev_compat
bash scripts/cargo-local-verify.sh build --locked -p op-host-web-server --bin op-host-web-server
node docs/testing/r258-svg-complex/replay-openpencil.mjs target/web-package-build \
  target/debug/op-host-web-server target/pen-alignment-workspace/r260-web \
  docs/testing/r258-svg-complex/reference.json stroke-css
```

`stroke-css` adds the five bands, the two paint probes, static motion
markers and real wheel zoom to the R258 browser flow. At 100% it checks
the complete fifth band, including the cap at the bend. At non-unit zoom
it checks all straight bands and the last entry, and records the cutoff at
the angled bend separately. The browser test mounts a disposable
file-bound editor, uses the real picker and Save route, and cold reopens
with a fresh daemon and browser. It does not mutate a persistent preview.
