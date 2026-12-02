# R58 · Who paints when the pointer reaches Top Play?

**Two Web owners did submit in the same browser frame, before Play received the
press.** One was the editor's normal hover repaint. The other was a direct
repaint from the top-bar tooltip's dwell polling loop. With reduced motion
the two even had the same draw-command signature. The Web fix keeps the
normal editor frame owner and requests one wake at the existing tooltip
deadline. Native code, Deck and authored Play, and the renderer are unchanged.

Integrated base `6dfe2df79d95ffd9999bbb36e90c949179f02573`. Product fix
`7afebae2d998251591406df9135ddb28efdeb438`. The replay was run before an
accessor-only refactor, then the commit was rebuilt. The replay and commit
release Wasm and JS glue are byte-identical. The archive contains both build
manifests and the comparison. CanvasKit is the same as the baseline.

[Replay commands and editable fixture](README.md) · [Computed results](evidence/summary.json) · [Raw traces and exact build/test receipts](evidence/traces.tar.gz)

## Attribution

Chromium delivers real `isTrusted` pointer/mouse/key events from CDP input.
The pointer travels from the canvas or tool strip toward the top bar before it
enters Top Play. The test observer records capture-listener delivery using
`performance.now()`, the native rAF timestamp and distinct callback ID at
each actual CanvasKit bridge submission, and the bridge `beginFrame` /
`endFrame` pair. The latter includes the product's surface flush. A separate
observer rAF records the browser cadence. Its own ticks are not submits.
Neither the probe nor the replay calls the render function or supplies an
animation timestamp. No screenshots are taken in the measured hover window.

Press delivery separates editor from Deck work. In the stripped baseline
reduced-motion fast-press control, callbacks 47 and 48 share rAF stamp
`5445.5 ms`. Their paints start at `5447.9` and `5451.6 ms`. Both have the
same intercepted draw-command signature `[280582723, 740069784]` and the
settled hover alpha `0.06`, with no intervening trusted input. The event's
`timeStamp` is `5448.8 ms`, but the capture listener receives `mousedown`
at `5456.0 ms`. Classifying on the former puts the second *editor* paint on
the wrong side of the press. The stationary no-click control repeats the
same pair without a press.

For caller attribution only, the separately built optimized named artifact
reports two distinct Wasm stacks reaching `CkInner::repaint`:

- `repaint_coalescer::schedule_frame` owns the normal input and hover tween.
- `tooltip_pump::ensure → raf_pump::start` initiates the separate direct
  repaint while it waits out the 450 ms dwell. It repaints even before there
  is a tooltip to draw. In normal motion that second sample can differ from
  the first because the host clock is sampled again within the same browser
  frame. In the named normal stationary hold, 11 stamps had two callbacks
  with no input in between. One pair had identical commands and the other
  ten had different signatures. This is not a claim that every removed
  submit had identical pixels.

A named normal hover trial also has a genuine standalone font completion
paint outside rAF from `web_fonts::apply_system_font_families`. On stock
normal stationary holds, one outside-rAF paint occurs before **and** after the
change at both widths. It is counted in total submissions, not a duplicate
rAF stamp. This path is not changed or filtered. The stripped stock lane
does not attach named stacks, and the diagnostic hashes selected graphics
command names/arguments, not GPU state.

The change lives in the Web mount's tooltip wake. On pointer entry it arms a
one-shot deadline. The callback rechecks the current visit and consumes the
wake into the ordinary repaint coalescer only if the tooltip is due and
eligible. A departed row, suppressed tooltip, dismantled mount or active Deck
cannot use the stale wake to render. Hover and leave sampling still go through
the normal motion path. There is no added frame cap or global frame filter.

## Paired release CanvasKit

Chrome 158.0.8127.37 under isolated headless profiles on this macOS Apple M5
Pro host, with a real GPU CanvasKit surface, WebGL2 and ANGLE Metal. Wide was
1298×1029 CSS at DPR 2, narrow 820×900 CSS at DPR 2. Same editable east Deck,
release toolchain, input paths and warmup in both builds. The totals below
count **submissions**, not visible frames or FPS. The duplicate column counts
exact browser rAF timestamps with multiple completed bridge submissions.
Counts are this replay, not a timing target or a claim on other workloads.

| CanvasKit lane | Stationary hover only, total before → after | Duplicate timestamps in that hold | Duplicate timestamps across all 8 controls | Hover then actual press, editor total |
| --- | ---: | ---: | ---: | ---: |
| Wide, normal | 39 → 12 | 10 → 0 | 37 → 0 | 38 → 11 |
| Narrow, normal | 39 → 12 | 10 → 0 | 37 → 0 | 38 → 11 |
| Wide, reduced | 30 → 2 | 1 → 0 | 4 → 0 | 29 → 2 |
| Narrow, reduced | 29 → 2 | 1 → 0 | 4 → 0 | 29 → 2 |

All four pre-/post-fix stable hover screenshots are byte-identical. Normal
motion still paints multiple intermediate wash opacities and settles near
150 ms. Reduced motion still paints the wash immediately, then the visible
tooltip as the only second stationary submit. The stationary tooltip first
appears at **449.9–466.8 ms** before and **465.3–469.1 ms** after in these four
captures. The configured dwell stays 450 ms. There can be one more browser
refresh in these samples because the deadline requests the next coalesced
frame. In a narrow hold-then-press control the tooltip remained at about
450 ms in both runs. No tooltip appeared on early retreat. The wash cleared
and moving to the adjacent button on the same row displayed the *Light mode*
label without changing the document.
[Wide hover](evidence/openpencil-wide-hover.png) · [Reduced narrow hover](evidence/openpencil-reduce-narrow-hover.png)

An additional reduced-motion digest run shows zero duplicate stamps on
stationary hover and on a fast press. Its actual pointer-to-delivery interval
was shorter than the baseline fast digest run, so the single fast press alone
is not a matched performance result. The stationary and four actual
pre-press spacings are the controls. The nominal waits (0/4/19/40 ms) are not
used as event timestamps.

## Route, keyboard and native regression

- Real presses entered Deck, Tab reached **Exit presentation**, and Escape
  restored the **Canvas** focus. All measured stage-entry and return sections
  had at most one bridge submit per rAF and none outside rAF after event
  delivery. Reduced motion was exactly one on entry and one on exit in every
  paired candidate press lane. Startup, settled Deck/editor and post-typing
  idle windows had zero submits. Back in the editor a real ArrowRight moved
  one board by 1 px, one Undo restored it, and the real `r58key` text input
  reached the command-palette paint. Passive actions left canonical document
  state unchanged and the scratch file's bytes and mtime were unchanged.
  [Wide Deck](evidence/openpencil-wide-stage.png) · [Narrow keyboard](evidence/openpencil-narrow-keyboard.png)
- The two-width R54 calibrated blank-split replay still launches B from no
  visible board, returns with only C visible, focuses Canvas, and can nudge
  the unseen B and undo once. Effective return zoom is 73% wide and 40%
  narrow for that fixture. The R48 narrow compatibility lane also verifies
  work-band selection, wrap, and the R37 return. No new Save/cold-reopen lane
  ran. The existing R54 Save/reopen receipts remain separate.
  [Browser offscreen return](evidence/openpencil-narrow-offscreen-return.png)
- The unchanged R15 routed Shader/SVG/mask actor ran three browser repeats.
  Submissions / observer rAFs were **50/50** each A replay, **50/50, 50/50,
  52/52** during A→B, **84/84** each stable B, **58/58** each B→A, and
  **0/18** each post-exit idle. The submit and state receipts keep the authored
  800 ms path, the final solo B Shader sample at 0.80000001 s, routed pixel
  samples and interactive state. They do not reinterpret Deck fades as
  authored animations.
- **859 Web library tests, 5 Native tooltip tests and 9 Native Deck/Skia
  integrations passed.** Native used the real host and Skia raster surfaces,
  not a desktop-system window. Formatter, widget boundary and duplication
  checks passed. The production diff is Web-only.
  [Native Skia offscreen return](evidence/native-narrow-offscreen-return.png)

## Public Pen visual control and limits

Fresh anonymous public Pen profiles went offline after loading and created
their own blank frame. In two stationary hovers per condition, the wide
normal wash settled near 150–152 ms and the narrow emulated-reduced wash near
149 ms. The visible `Start presentation` label first crossed sampled
opacity 0.015 at 550–565 ms wide and at 548–549 ms narrow. Neither early
retreat showed that label. These are observations of the public UI, not its
private thread, compositor, configured delay or ease. Width and motion
preference are confounded in these Pen samples. Offline Pen showed an Inter
font-availability toast, so the capture is not a font comparison. This
reference does not change the OpenPencil dwell, label or motion policy.
[Public Pen editor](https://app.pen.dev/) · [Wide capture](evidence/pen-wide-hover.png) · [Narrow capture](evidence/pen-reduce-narrow-hover.png)

R58 verifies Web top-bar approach/retreat in the editor, not OS window
boundary, full-screen permission, scan-out, or a rewrite of independent paint
owners. It does not touch document formats, fixture contents, other UI lanes,
export, the FX-06 gate, or remote state.
