# R69 · Framing after a real Slides click

Plain desktop Slides row clicks now fit the selected board in the editor's
work band. The first click from no selection, A→C and a repeat click after
pan or zoom use the same rules. Keyboard, assistive activation, modified
clicks, touch, PDF and the Play-return camera retain their previous routes.

| Synthetic board | CSS viewport · DPR 2 | Old CanvasKit | Pen | R69 CanvasKit | Limiting axis |
| --- | --- | ---: | ---: | ---: | --- |
| Original A, 630×420 | 1298×1029 | 93% | 87% | 87% | Width |
| Original C, 500×260 | 1298×1029 | 100% | 110% | 110% | Width |
| Original B, 260×300 | 1298×1029 | 100% | 212% | 212% | Width |
| Original A / C / B | 820×900 | 17 / 22 / 42% | 12 / 15 / 28% | 12 / 15 / 28% | Width |
| Portrait C, 500×1400 | 1298×1029 | 63% | 60% | 60% | Height |
| Portrait C, 500×1400 | 820×900 | 22% | 15% | 15% | Width |
| Portrait B, 90×1440 | 820×900 | 52% | 49% | 49% | Height |
| Portrait C / B | 1044×765 holdout | 44 / 43% | 41 / 40% | 41 / 40% | Height |

Percentages are the displayed UI values. Across 40 calibrated row-click
samples, including repeats and collapsed Inspector, the largest candidate
versus Pen difference in any selected fill edge was **0.5 CSS px**.
This measures the plate geometry, not whole-window pixel identity.
[Recomputed envelope and input data](evidence/summary.json).

## What the controlled inputs showed

- The fit band began after the floating toolbar plus its 8 px gutter, at
  x=438 for all three observed sizes. Its right edge was the expanded
  Inspector's left edge, at x=1069, 591 or 815. Hiding that Inspector exposed
  other boards but did not move C or change a subsequent fit on B or C.
  The click framing reserved the full expanded right edge even when hidden.
- Original A, C and B each filled the same horizontal span within a given
  window. Their varying widths yielded different gains including 212%.
  The stable x center was the middle of the work band. Fitting with 40 px
  inside each side predicted the edge of the selected frame before its
  roughly one-CSS-pixel selection stroke.
- An unchanged C width with a much greater height made the wide fit switch
  from 110% to 60%, while narrow C remained 15%. Narrow portrait B has
  enough width to hit the independent vertical limit. Tall selected fills
  then ran from y≈99 to y≈930, 801.5 or 666.5 for H=1029, 900 or 765.
  This independently supported the 98 px inset on both sides of the full
  stage height and an H/2 center. The holdout was consistent with the two
  primary heights. These are measured geometry rules, not knowledge of
  Pen's private layout or zoom implementation.
- At 820×900 with original C selected, the adjoining visible B remained
  mostly to the right of C. Its Pen envelope was
  `[561.5,310.5,591,353.5]` with Inspector expanded, and
  `[561.5,310.5,599,353.5]` collapsed, in left/top/right/bottom CSS px.
  The candidate gives `[561.5,310,590.5,353.5]` and
  `[561.5,310,599,353.5]`. The old expanded fit placed B at
  `[558.5,267,590.5,332]`. A selection stroke or a rounded panel can
  cover pixels without changing those projected board positions.
- A held press, including C pressed with A selected, did not move the
  editor or change the selection. The release did. In both products a
  repeated click refit after a delivered wheel pan. The original C also
  refit after the 100% zoom command in Pen and from a different zoom in
  the candidate. These are stationary endpoints. Click-time animation
  was not measured.

The images are from Chrome 158.0.8127.37 on the same Mac using an anonymous
offline scratch draft in Pen and a managed loopback CanvasKit release
stage. Both products used new profiles. The raw receipts include the
visible rail/Inspector geometry, trusted event delivery and original
palette pixel envelopes. Sampling accepts exact opaque fill runs, excludes
the UI rail and Inspector rectangles and reports only visible ink.
[Anonymous Pen entry](https://app.pen.dev/).

[Wide original in Pen](evidence/pen-wide-c.png) ·
[Wide before](evidence/before-wide-c.png) ·
[Wide after](evidence/after-wide-c.png) ·
[Narrow original in Pen](evidence/pen-narrow-c.png) ·
[Narrow before](evidence/before-narrow-c.png) ·
[Narrow after](evidence/after-narrow-c.png) ·
[Holdout portrait in Pen](evidence/pen-holdout-portrait.png) ·
[Holdout after](evidence/after-holdout-portrait.png) ·
[Native Skia narrow](evidence/skia-narrow-c.png).

## Return and regression boundaries

In every lane, present from selected C and Escape returned to the exact
pre-Play C fill envelope within the same runtime. The independent pan
control also returned to the *panned* camera, not a fresh fit. The two
runtimes' wheel gains differ, so compare each return to its own measured
starting pose. Product C was still selected and its real Inspector name
field could take input. The Deck stage bounds were unchanged between the
two CanvasKit builds. On the original deck, the selected PDF was one
500×260 page in Pen and in both product builds. The CanvasKit replay checked
the canonical doc and disposable scratch file bytes for equality. Native
host tests also checked unchanged document and empty history for this
route, and exact pre-Play pan/zoom restoration.

Escape **while editing with a Slides row focused**, not Escape from Play,
is separate. Immediately after re-clicking C following the deck return,
Pen cleared selection and reframed original C to 156% wide and 60% narrow.
OpenPencil cleared selection without that second fit. R72 later isolated
this as an interrupted row-fit transition, not the behavior of a settled
selection. [R72 timing and stable controls](../r72-slides-escape/README.md).
No change was made to that keyboard behavior, focus ordering or R54's
blank-screen return. No new policy is inferred for other panels, live
sidebar motion, blocked apertures, touch, tiny zoom limits, unclipped
overflow cases, or different Play destination boards. Existing product
zoom limits are retained. The further native evidence is the real host
routing into raster Skia, not a macOS or Windows application window.

## Regressions on the integration base and candidate

- Release CanvasKit baseline `0fc4ea2ba` and candidate `4315eba87` used
  the same CanvasKit artifact and Chrome 158 ANGLE Metal backend. The
  five shapes/view lanes each ran independently on Pen, before, and
  after. Product proof includes actual WebGL context creation, CanvasKit
  Wasm transfer, and a new file-bound managed daemon per lane.
- R54's untouched offscreen B return passed at both primary CanvasKit
  sizes. The editor retained 73% wide and 40% narrow composition with
  C exposed, B still selected and nudge/one Undo valid. The R27/R32
  compatibility replay in the narrow window also kept the loop,
  Fit/100%, Escape and idle behavior.
- The unchanged R15 routed Shader/SVG/mask fixture passed three normal
  Play trials per release. A replay, A→B and stable B submitted 50/50,
  50/50 and 84/84 frames per observed rAF group in all three candidate
  trials. B→A submitted 58/58, 58/58 and 59/59, and the closed editor
  had zero idle submissions. There were no duplicate timestamps in the
  audited phases. The first candidate standalone incoming frame was
  800–816 ms on A→B and 801–802 ms on B→A, consistent with the authored
  800 ms transition and the next browser tick. Terminal pixel samples
  matched the baseline. These are CanvasKit submission receipts, not
  display FPS or scan-out.
- All 32 shared Slides flow and seven native host tests passed. The
  native deck includes first press/release, panes, repeated click, the
  tall cases, PDF intent, panned camera restoration, and existing R66
  keyboard/reorder and R54 blank composition regressions. The original
  R66 browser replay also passed both widths and the long-list scroll
  controls, including canceled clicks and one Undo after a real reorder.
  [Raw replay and native receipts](evidence/traces.tar.gz).
