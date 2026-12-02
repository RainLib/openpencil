# R87 · A new slide takes the requested Play zoom

In both observed Pen layouts, changing slides during a Fit ⇄ 100% zoom cut
straight to the requested preset on the new slide. The OpenPencil baseline
showed the correct slide immediately, but kept zooming it at the outgoing
slide's pace. This patch settles the zoom at the same shared Rust state
transition that changes the board. It does not change the curve of either
uninterrupted zoom or same-slide reversal.

## What the browser showed

Both sides ran in Chrome 158.0.8127.37 on the same machine in dark mode, at
1298 × 1029 or 820 × 900 CSS pixels and DPR 2. On [public Pen](https://app.pen.dev/),
a fresh blank anonymous draft went offline before drawing the same two
640 × 420 white boards and 220 × 120 gray markers as the editable
[OpenPencil fixture](../r27-presentation/two-slides.op). The gray marker
distinguishes A from B without inspecting product internals. OpenPencil
loaded a disposable copy in a separate, loopback-only daemon using the
[R82–R84 release package](../r82-r84-release/evidence/verification.json)
already available at the R87 base. No sign-in, existing documents, or
browser storage was inspected and no preview was changed.

The same zoom control coordinates were used on both sides
(1208, 1003 wide and 730, 874 narrow). Each run had four ordinary round
trips, two directions of same-slide reversal at nominal 72, 146, and 230 ms,
and two slide changes at nominal 146 ms. The measured input was trusted
Pen click or OpenPencil mouse-up, followed by the same arrow key.
Compositor PNG times use Chrome's timestamp minus the page time origin and
the trusted input timestamp. These are sampled observations, not a Pen
timing contract or display frame-rate measurements.

### The interruption

The outgoing slide was still between presets before every switch. The
amount below is normalized from the cast's own endpoints, with 0 meaning
Fit and 1 meaning 100%. The last column counts visible in-between frames
of the **new** slide. It excludes normal zoom frames on the outgoing one.

| View | Requested preset | Pen first new frame | OpenPencil first new frame | Near target after arrow, Pen / OpenPencil | Moving frames, Pen / OpenPencil |
| --- | --- | ---: | ---: | ---: | ---: |
| Wide | 100% | 1.000 | 0.896 | 18 / 130 ms | 0 / 6 |
| Wide | Fit | 0.000 | 0.192 | 20 / 203 ms | 0 / 11 |
| Narrow | 100% | 1.000 | 0.896 | 26 / 97 ms | 0 / 4 |
| Narrow | Fit | 0.000 | 0.184 | 26 / 138 ms | 0 / 7 |

At the first new wide frame the old product was about 60 CSS pixels too
wide going to 100%, or 111 pixels too narrow going to Fit. The same sample
was off by about 10 or 18 CSS pixels in the narrow view. Even the narrow
case is distinguishable from PNG quantization. These are unmodified
first-incoming compositor frames. [Wide Fit Pen](evidence/pen-wide-fit.png) ·
[Wide Fit baseline](evidence/baseline-wide-fit.png) ·
[Narrow 100% Pen](evidence/pen-narrow-actual.png) ·
[Narrow 100% baseline](evidence/baseline-narrow-actual.png)

### Ordinary motion, reversal, and Escape

Median first sampled 50% / near-target times (ms) in the four uninterrupted
trials. “Near” means within 1.2% of the wide or 3.5% of the narrow cast's
total travel. Full-DPR settled rectangles were checked separately and
matched within 0.5 CSS pixel per edge. The 100% boxes are exactly 640 × 420
CSS pixels in both sizes.

| View | Fit → 100%, Pen / OpenPencil | 100% → Fit, Pen / OpenPencil |
| --- | --- | --- |
| Wide | 90 / 324 vs. 82 / 282 | 99 / 332 vs. 96 / 346 |
| Narrow | 87 / 287 vs. 77 / 247 | 102 / 294 vs. 92 / 290 |

In both products, two toggle presses with the recorded separation
reversed the zoom on the same slide. For the wide 149 ms interruption
toward Fit the turning amount was 0.836 in Pen and 0.854 in OpenPencil.
Both took multiple samples to return. The archive includes the other
turning poses and the residual timing differences. R87 leaves those
uninterrupted and reversing curves as they were.

Escape while zooming returned to the editor. The baseline OpenPencil
replay checked the identical selection, document JSON, fixture bytes, and
visible editor board-edge placement before and after. The patch leaves
Escape, zoom preference changes, ordinary stage navigation, and the
authored [R15 Shader/SVG preview](../r15-play-frame-owner/README.md) on their
existing paths. This observation does not say anything about Pen hotspot
support or its other presentation behaviors.

## Implementation and verification

Successful step, cycle, and first/last navigation share a board change
in `EditorState`. It retires the outgoing zoom wake but keeps the latest
target. The existing stage projection calculates Fit or 100% from the
incoming board's dimensions. Clamped or repeated navigation does not
touch the track. Native and CanvasKit already use this Rust state. No DOM
animation, editor viewport write, or authored-timeline change was added.

The crate regression covers real and no-op navigation and exact target
and wake state. The native R32 test now continues a same-slide reversal,
then checks the new board's very first Skia paint in both directions in
both viewports, using an arrow key and the actual Previous button. The
worker captured the reference and release baseline and did not build or
run the Rust candidate. The strict browser and native replays below are
for the integration build owner. The archived baseline also passed the
reduced-motion endpoint check in both sizes and failed the strict
incoming-frame check when used as the candidate.

`rustfmt --check`, script syntax, and `git diff --check` passed. The
repository-wide widget boundary check reports the same two references
in `op-host-web/src/a11y_dom.rs` at the base revision. The duplication
check requires the absent `vendor/jian` submodule in this child.

## Replay

Use Node with `WebSocket` and `fetch`, and the same Chrome version for all
browser lanes. `R11_CHROME` can point to its executable. The replay runs
its own disposable profiles and document fixture. It neither builds
anything nor changes the existing package or running preview.

    r87="$PWD/docs/testing/r87-presentation-motion"
    proof=$(mktemp -d)
    export OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/existing/op-host-web-server
    for size in wide narrow; do
      node "$r87/replay.mjs" pen "$size" "$proof/pen-$size"
      node "$r87/replay.mjs" op "$size" "$proof/baseline-$size" /absolute/baseline/web-package
    done
    node "$r87/measure.mjs" "$proof"/pen-* "$proof"/baseline-* > "$proof/baseline.json"
    node "$r87/compare.mjs" "$proof/baseline.json"

Or use the [retained frame measurements](evidence/reference-and-baseline.json.gz)
in place of `baseline.json`. This contains only trusted input times, matched
board bounds and markers, and capture metadata. It has no Chrome profile,
native build, or binary.

    for size in wide narrow; do
      node "$r87/replay.mjs" op "$size" "$proof/candidate-$size" /absolute/candidate/web-package
      node "$r87/replay.mjs" op "$size" "$proof/reduced-$size" /absolute/candidate/web-package reduce
    done
    node "$r87/measure.mjs" "$proof"/candidate-* "$proof"/reduced-* > "$proof/candidate.json"
    node "$r87/compare.mjs" --strict "$r87/evidence/reference-and-baseline.json.gz" "$proof/candidate.json"

The strict gate requires the first measured incoming frame to be on the
requested endpoint in both viewports and directions, fresh same-slide
motion and reversals with normal preferences, and immediate endpoints
with reduced motion. It also checks matching stable bounds and same
editor artwork placement after Escape. Run the Rust cases
`preview_slideshow::tests` in `op-editor-core` and `r32_presentation_zoom`
in `op-host-native --features gl-host` from the integration build, using
the shared target.
