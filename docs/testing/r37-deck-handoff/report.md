# R37 Deck camera handoff

**The motion is in the camera.** In the anonymous Pen editor, the live board changes position and scale after editor chrome disappears. Escape brings the editor chrome back over a board that is still moving. The inactive board dims separately on entry while the active board remains opaque. OpenPencil now moves the real canvas on both legs, using the same frame owner and the existing editor and stage endpoints. [Public Pen Web](https://app.pen.dev/) · [Reproduction](README.md) · [Derived trace checks](evidence/gate.json)

## What Pen showed

Chrome 158.0.8127.37 on macOS 26.7.3 / Apple M5 Pro, isolated headless compositor, dark mode, page scale 1, DPR 2. Both sizes used the same disposable, anonymous two-board design rebuilt with Frame and Rectangle tools from the geometry of [the R27 `.op`](../r27-presentation/two-slides.op). The network was disabled before drawing. Three Slides → Present and Escape pairs were captured at each width, plus a changed-slide return, two interrupted entries, and resize on each leg.

`(x, y)` is the projected top-left corner in CSS pixels. Scale comes from the visible 640×420 white board height, or the 220×120 off-center marker if the board edge is clipped. A cast frame sometimes has a readable y/scale but no readable x because editor chrome occludes the marker edge. Unreadable values stay missing. Stable rectangles below use full DPR screenshots.

| Pen browser | Editor pose before and after a same-board launch | Stage Fit pose | In-flight evidence |
| --- | --- | --- | --- |
| 1298×1029, board B | (391.7, 531.5) at 0.995× [editor](evidence/pen-wide-editor.png) | (40.3, 115.0), 1217.5×799.0 at 1.902× [Fit](evidence/pen-wide-fit.png) | +42.1 ms entry (339.0, 469.5) at 1.132× with sibling `[109,109,110]` [frame](evidence/pen-wide-moving-in.png). +81.7 ms Escape (167.1, 261.7) at 1.579× with editor rails [frame](evidence/pen-wide-moving-out.png). |
| 820×900, board A | (390.3, 73.5) at 0.995× [editor](evidence/pen-narrow-editor.png) | (40.0, 207.0), 739.8×485.5 at 1.156× [Fit](evidence/pen-narrow-fit.png) | +78.1 ms entry (253.4, 125.8) at 1.057× with sibling `[55,55,57]` [frame](evidence/pen-narrow-moving-in.png). +81.7 ms Escape (138.2, 171.3) at 1.107× with editor rails [frame](evidence/pen-narrow-moving-out.png). |

The narrow sibling was `[153,153,154]` at +44.8 ms during entry, `[55,55,57]` at +78.1, `[29,29,32]` at +111.4, and at the dark background `[24,24,27]` by +144.8. At +81.7 ms during narrow Escape, one sample of the returning sibling is already `[255,255,255]`. The canvas element remains opaque with no CSS transform on the top-level canvas. A camera and context mask explain the visible result, not a fade between two static screenshots. The old R32 [entry](../r32-presentation-camera/evidence/pen-wide-enter-separate.png) and [exit](../r32-presentation-camera/evidence/pen-wide-escape-separate.png) shots agree with this distinction.

The first sampled disappearance of editor rails was +23–28 ms, and the first sampled reappearance on Escape was +29–34 ms. These are compositor samples relative to trusted `click`/`keydown` time, not exact onset or monitor present times. Frame spacing was nominally 16.67 ms but the whole capture windows had gaps up to 167 ms. Cast samples were about 2.0 or 1.75 CSS pixels per pixel wide/narrow. Focus after Escape was `BODY` in this sample.

| Separate model for the scale excursion | Warm legs and points | Quartic candidate | Normalized RMS error |
| --- | --- | --- | --- |
| Enter | 4 legs / 123 points | 445 ms, fitted offset +28 ms | 1.53% |
| Escape | 4 legs / 117 points | 395 ms, fitted offset +40 ms | 2.98% |

`measure.py` fits linear through fifth-order nominal curves to repeats 2 and 3 at each size, weighting each leg equally over input-relative 0–550 ms. Repeat 1 is retained in the raw archive. A fifth-order entry candidate at 535 ms fitted almost equally well (1.51%). The exit offset hits the 40 ms search limit. Thus the quartic curves are serviceable approximations, not private timing constants or an independently fitted x/y easing. OpenPencil does **not** add the fitted input offset as a delay. These measurements are separate from R32's Fit/100% lens.

With Frame 2 selected initially, Pen's actual **Slides → Present** launched B in wide and A in narrow, matching the board at the editor camera. A same-slide return kept the pose but selected the shown board. After changing slides in Play the editor returned to the new board, wide A near `(478.9,334.5)` at `0.856×` and narrow B near `(479.4,426.5)` at `0.111×`. In both lanes the next ArrowRight changed the selected board's X field from `-285` to `-284`; one real Undo restored it. [Wide return](evidence/pen-wide-editable-return.png) · [Narrow return](evidence/pen-narrow-editable-return.png)

Escape landed at +70.5/+160.1 ms wide and +71.0/+161.3 ms narrow in the interrupt runs. With narrow B, the incoming camera was at `0.454×` in the +110.8 ms sample and continued to about `0.695×` as the editor reappeared at +194 ms, then reversed toward `0.111×`. Resize during entry settled at the new viewport's Fit, and resize during return restored the pre-launch editor pose at the original viewport. These are **settled and directional** observations. We did not fit the transient resize overshoot, identify timing for other Pen Play entry points, or establish a new Pen fullscreen or live reduced-motion policy.

## Scoped implementation and OpenPencil verification

The camera is transient screen space in `DeckCameraHandoff`, running on the existing preview time source. The stage paints the same live scene once and masks only outside the active slide during entry. Teardown re-exposes the real editor immediately. Its temporary paint camera returns from the current Deck pose while canonical hit testing, keyboard actions, history and storage stay editor-owned. Only a Slides panel launch with a single selected deck board follows the current slide on return. The ordinary Play/shortcut path still restores the existing selection and camera. The rail return uses OpenPencil's own frame-to-fit geometry, not Pen editor pane dimensions. A key edit, viewport edit or document switch can retire the temporary camera, and the first canvas press during an unfinished return settles it to avoid picking an object at an unsampled position. Exact Pen pointer routing in flight was not captured.

| OpenPencil release CanvasKit | Editor A and stage A | Moving after input | Real editable rail destination |
| --- | --- | --- | --- |
| Wide | A near `(386.5,52.0)` at `1.000×` in the editor. Stage `(40.2,115.0)`, 1217.5×799.0 at `1.902×`. [Fit](evidence/op-wide-fit.png) | +27.0 ms entry `(342.8,59.9)` at `1.113×`, sibling `[165,165,166]` [frame](evidence/op-wide-moving-in.png). With chrome back at +22.6/+39.2 ms, lower edge of A moves between y873.2 and y809.2 [frame](evidence/op-wide-moving-out.png). | Next slide followed by Escape selects A near `(434.5,348.5)` at `0.914×`. [Returned editor](evidence/op-wide-editable-return.png) |
| Narrow | Same editor A position, clipped by the narrower panels. Stage `(40.5,207.5)`, 739.0×485.0 at `1.155×`. [Fit](evidence/op-narrow-fit.png) | +53.1 ms entry `(278.6,101.4)` at `1.044×`, sibling `[77,77,80]` [frame](evidence/op-narrow-moving-in.png). With chrome back at +35.9/+52.6 ms the lower edge moves between y650.1 and y622.1 [frame](evidence/op-narrow-moving-out.png). | Next slide followed by Escape selects B near `(435.7,441.0)` at `0.167×`. [Returned editor](evidence/op-narrow-editable-return.png) |

For the generic launch in both sizes, baseline and fixed PNGs are byte-identical for the untouched editor, settled Fit, settled 100%, same-slide return and resize-then-return. Resizing while entering converges to the opposite stage size, while interrupted entry returned to the byte-identical editor at +68.1/+157.6 ms wide and +67.2/+156.6 ms narrow **Escape input offsets**. The fixed rail destinations differ by design. Each accepted a nudge on the actual selected board, and one Undo restored its exact prior pixels and canonical pages. Escape after toolbar Tab restored `Canvas` accessibility focus, and ArrowRight about 103 ms into the exit edited the original live rectangle. Cyclic first/last, Home/End, R32 Fit/100% reversal and idle remained intact.

The document version and disk bytes did not change through passive Play/Escape. A separate actual File → Save wrote only the scratch copy, with the original design pages, Slides scenario and active page 0. Reopening the saved copy in a new daemon/canvas and using Play again preserved the saved SHA-256 and page 0. See the Save and reopen receipts in [the derived gate](evidence/gate.json).

## Frame ownership and reduced motion

The stock baseline and fixed builds used the same CanvasKit `2abfa191…` (release WebGL 2, ANGLE Metal Apple M5 Pro) and same bridge probe. The release Web module, glue and probe manifest replayed for the fix byte-match a restage from `85bdbacd1`; [build digests](evidence/builds.json). CanvasKit `beginFrame/endFrame` and native rAF timestamps are recorded separately from compositor samples. They are submissions, not visible FPS or GPU scanout timings.

| Static Deck operation | Stock baseline bridge submits | Fixed bridge submits | Observed rAF timestamps in fixed capture window |
| --- | --- | --- | --- |
| Wide enter, 3 repeats | 1 / 1 / 1 | 28 / 27 / 28 | 47 / 47 / 47 |
| Wide Escape, 3 repeats | 1 / 1 / 1 | 25 / 25 / 25 | 47 / 46 / 46 |
| Narrow enter, 3 repeats | 1 / 1 / 1 | 28 / 28 / 28 | 47 / 46 / 47 |
| Narrow Escape, 3 repeats | 1 / 1 / 1 | 25 / 25 / 25 | 47 / 49 / 47 |
| Reduced first enter, wide / narrow | Wide measured 1 in the stock run | 1 / 2, on distinct rAFs | 48 / 49 |
| Reduced second enter, wide / narrow | Wide measured 1 | 1 / 1 | 47 / 46 |

Fixed normal entry's last bridge end was +448.3…458.9 ms, and Escape's was +404.6…412.2 ms relative to input. The measured Deck phases had zero duplicate-rAF and zero outside-rAF submissions. Stable Play and editor idle each produced zero submits in 400 ms. Reduce Motion reached the exact same terminal pixels on the first shown stage at +18.7/+25.9 ms wide/narrow, with no intermediate camera. The second narrow submission (bridge ended +44.9 ms) presented the same settled geometry on a separate rAF. The two reduced exits each submitted once per run.

The first reduced activation is an opportunistic baseline edge. The stock replay did not reproduce it on this run, but the separately built **named release** did. The first submit at page time 1366.5 ms came from `CkInner::repaint → mount_ck → repaint_coalescer::schedule_frame` inside rAF 1361.8. At 1369.5 ms another `CkInner::repaint` ran outside rAF below an erased `WasmClosureFnOnce` callback. That identifies the paint route, not the original network/font source of the completion. The name table is from the exact Wasm that ran and is not applied to stock. Now the Deck-only `RepaintContext::repaint` forwards the wake to the existing owner when presenting or returning, keeping completion wakes without the direct second submission. No non-Deck owner, rates, clocks or I/O completion semantics were changed.

The independent R15 routed Shader/SVG/mask fixture ran three more times on this release. A replay had 51/50/50 submits and A→B 50/50/50, each one-per-rAF. B settled at 85/84/83 submits for 85/84/83 observed rAFs, B→A at 58/58/59, and closed idle at 0/0/0. A→B's first B-only shader clock was 817/816/801 ms, with the preceding dual frame still below the authored 800 ms boundary. The checked outgoing clock stayed frozen, and final mask/vector/shader and bound-state samples were retained. Native regression also samples 0/400/600/800 ms independently. No FX-06 export gate or format changed.

## Host and limits

Five library suites and four targeted integrated tests total **5,890 passed, 8 ignored, zero failures**. The native lanes use the real host, controlled timestamps and Skia raster at 2×, checking initial camera, sibling dim, resize continuity, terminal wake, live editor nudge/Undo, and the instant reduced path. [Native entry pixels](evidence/skia-entry-context.png) · [Native editor pixels](evidence/skia-return-editor.png). The pre-existing R6 stable-stage pixel assertion is still exact, now sampled after entry motion rather than at Play's input timestamp. A macOS monitor/window and Windows OS integration were not tested. These raster and headless Chrome traces do not establish physical display timing, reference OS behavior, or an exact compositor easing match.

The full raw archive is local at `/private/tmp/op-r37.UaiX9C/r37-raw.tar.gz` (SHA-256 `08aa98193cd1a36e7d0a797c3b7dc191a639d733d3dc43627c913065d1cd11ce`). It retains inputs, full bridge receipts and Chrome casts for each repeat, stable PNGs, native images and logs, the named baseline symbol table, and product Save/reopen receipts with the saved scratch copy. The smaller `evidence/` directory is sufficient to review the key changes without unpacking the traces. Neither a user document nor a login was used.
