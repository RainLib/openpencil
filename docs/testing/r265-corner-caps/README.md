# R265 · Closed stroke cap corners

The R262 misses came from two different pieces of geometry. A square cap
extends only into the gap. If its tangential reach crosses a vertex, it
continues on the next edge and uses the authored join. It must not cover
the painted half of a bevel or round join on the other side of the dash.
For Outside Round, two oppositely shifted cap outlines are unioned before
clipping. The inward outline usually vanishes, but can reach a different
edge. At a dash spanning the close seam the inward outline can still
contribute there. A centered dashed Round File SVG uses the measured
round shapes on its original-width stem instead of browser dash caps.

## Reference and scope

The actual Pen file chooser loaded a disposable SVG and the Inspector
set the recorded Cap, Join, Position, Dash and Gap. The public guest went
offline before editing. The [reference manifest](reference.json) records
the source digest, canvas crop, each setting and each PNG digest. The
34 poses include both winding directions, an inward vertex, three
different outside corners, Miter, Bevel, Round, and cadences with or
without a dash spanning the seam. Independent vector renders and
Chromium opening the product's actual File SVG match every exact-colour
pixel in all 34 reference crops.

CPU Skia also closes the 64-pixel Square Outside gap on the original
sample. Round and round-join AA can still differ on that CPU raster
target. Projecting RGB onto the stroke over the local background shows
1,484 differences above 0.02 in 433,160 samples and none above 0.5.
The largest estimated coverage difference is 0.305. This is not evidence
that every arbitrary curve, pattern, or GPU driver is identical. The
document keeps its dash array and original paint and geometry fields.

The [optimized package receipt](release-receipt.json) records 34 exact
File SVG masks and 36 exact CanvasKit masks, including the live cadence
edit and Undo. The same package passed supported Canvas Play at DPR 1/2,
two-width Chat, and the document-backed library's review and editable-copy
workflow. Its editor Wasm measured 6,284,949 gzip bytes with no `env.*`
imports. Packaging shortened only the matched private Wasm and JS import
keys. There is no change to the Rust release profile or 6 MiB gate.

## Replay

    OPENPENCIL_PEN_STROKE_CAPTURE="$PWD/target/pen-alignment-workspace/r265-product" \
      bash scripts/cargo-local-verify.sh test --locked -p op-render-export --test pen_stroke_parity -- --nocapture
    node docs/testing/r265-corner-caps/native-coverage.mjs \
      target/pen-alignment-workspace/r265-product
    node docs/testing/r265-corner-caps/replay.mjs \
      target/web-package-build target/debug/op-host-web-server \
      target/pen-alignment-workspace/r265-product target/pen-alignment-workspace/r265-web

Use the optional final argument --svg-only for an offline Chromium
replay of only the actual File SVG. The full replay loads an isolated
CanvasKit editor, changes the cadence with trusted Inspector input and
undoes both edits. It requires the candidate bundle and the local daemon
but does not build or replace either.
