# R63 · Top Play tooltip

**The Deck tooltip now says “Start presentation” and displays the already
bound primary-Enter chord.** Its placement, contrast and measured fade are
shared by release CanvasKit and Native Skia. The R58 one-shot still only
requests a repaint. Both the wash and the tooltip envelope paint through the
same existing editor frame owner. The authored preview clock is untouched.

Base `2b3be4b89c5afc2f1afef7167bc09f29d5d5b022`, shared implementation
`e4465d3d16f0132fd304145c2db51bb93a693b69`, flat final skin
`945f680111fd0f3f6b904a195e69eaac03613158`. The reused baseline artifact
has the same product source as R58's evidence-only tip. The shipped Web
matrix runs the latter release Wasm with the unchanged CanvasKit bytes.
[Reproducible commands](README.md) · [Computed data](evidence/summary.json) · [Original traces and build receipts](evidence/traces.tar.gz)

## What Pen actually showed

Fresh public anonymous drafts were created with a real Frame gesture after
the app went offline. The Settings appearance control picked real dark and
light modes. Two holds per condition used 1298×1029 and 820×900 CSS at DPR 2.
At each width and theme both motion preferences ran within one draft and
viewport, with the order reversed for the light runs. The runner took no
screenshots or screencast during the timing holds. Chrome
158.0.8127.37 ran in isolated headless profiles on macOS/Apple M5 Pro.

| Sample | First label sample above opacity .015 | First full-strength sample | After departure, below .015 |
| --- | ---: | ---: | ---: |
| Pen normal, 8 holds | 546–553 ms | 680–686 ms | 132–136 ms |
| Pen emulated Reduce, 8 holds | 548–553 ms | 677–686 ms | 131–136 ms |
| OpenPencil R58, 16 holds across both modes | 463–471 ms | same sample | <1 ms at bridge |
| OpenPencil R63 normal, 4 delivery holds | 550–554 ms | 683–687 ms | 132.8–133.4 ms at bridge |
| OpenPencil R63 Reduce, 4 delivery holds | 533–554 ms | same sample | <1 ms at bridge |

The Pen samples are public computed styles observed at browser rAF after
trusted pointer delivery. An opacity-zero box was sometimes present at
512–521 ms. That is neither first visible nor evidence of a private delay.
The Play background wash settled in about 144–154 ms in all four matched
preferences and viewport/theme combinations. Its settled CSS alpha was .10
in dark mode and .05 in light. Emulating Reduce did not remove Pen's wash or
tooltip animation in these captures. That does not establish what the app
does under a different accessibility or app setting.

The Settings button beside Play had the same height, placement, theme
polarity and cold timing. Across the four lanes, the actual 4 px gap did not
restart the dwell if a tooltip had already opened. Reaching Play after an
actual 35, 135, 201 or 335 ms gap produced a full-strength label at the
next sampled refresh (13–15 ms). The 416, 503 and 653 ms gaps waited
about 549–550 ms. Switching from a still-cold neighbor also waited again.
Leaving a settled tip animated it out. A measured interrupted departure
from about 0.64 opacity fell below the threshold in about 81 ms instead of
starting a new full-length fade. Short holds and the outer edge points
outside the 28×28 control did not display Play's tip. Genuine mouse presses
at the button entered Pen's stage with and without an existing tip.

Pen's observed Play, Settings and Goodies DOM buttons had `tabIndex=-1` in
the supplementary run. Real forward/reverse Tab did not reach Play there.
This does not prove the absence of a keyboard presentation command. Native
product semantics in this report are not inferred from the reference DOM.
[Pen wide dark](evidence/pen-wide-dark.png) · [Pen narrow light](evidence/pen-narrow-light.png) · [Public editor](https://app.pen.dev/)

## Product fit and remaining differences

The implementation uses a 530 ms cold dwell, a 150 ms eased fade and
0.95→1 scaling around the button's lower center. The 400 ms warm interval
is inside the measured transition between the reference's last warm and
first cold gaps. An interrupted entrance only retires the currently visible
amount. The numbers describe OpenPencil's approximation. They are not
Pen configuration values or a claim of exact easing. Reduce Motion keeps
the intentional delay but omits tooltip fades, scale and hover wash
animation. Complete removal in the normal bridge trace is 150–167 ms
after leaving, later than the matched opacity-threshold crossing. The
existing Play wash palette and feel remain in place.

At both actual viewport sizes the 28×28 hit area remains at
`[viewportWidth-48, 12, 28, 28]`. The stable bubble is at y=46, height 28,
with an 8 px rounded radius and about 8 px of right margin. The arrow sits
under the button center, outside its hit area. The body color was
`#FAFAFA` on dark and `#18181B` on light in both products. The actual
width of the English Play bubble was **155.74 px** on OpenPencil CanvasKit
versus **159.39 px** on the public Pen capture. The correct text family is
measured per host and the bubble remains inside the window. Font metrics,
hint spacing and caret contour are not pixel clones. The final body is flat,
without Pen's soft shadow. The authored dark sheet in the light OpenPencil
capture matches the dark bubble fill behind its readable label. The page
background was intentionally left as authored. The reference's offline Inter
toast is visible in some screenshots and is unrelated to the Play tooltip.
No property-editor tooltip, canvas renderer or document property changed.
[R58 baseline](evidence/base-wide-dark.png) · [OpenPencil wide dark](evidence/web-wide-dark.png) · [OpenPencil narrow light](evidence/web-narrow-light.png)

Independent lossless Chrome captures picked up the first median 3 RGB-count
change in a mask of the settled bubble body. The numbers below are relative
to trusted pointer delivery. Bridge span is the first sampled visible
beginFrame→endFrame interval, not exclusive CPU or GPU time.

| Wide, dark, normal cold capture | First visible bridge span | First captured pixel change | Within 0.5% of full pixel change |
| --- | ---: | ---: | ---: |
| Public Pen | — | 560 ms | 677 ms |
| Initial OpenPencil blur, two films | 44–48 ms | 610–611 ms | 694 ms |
| Test-only skip of that blur, same Wasm | 27.5 ms | 594 ms | 694 ms |
| Rejected three-contour shadow | 61.4 ms | 628 ms | 695 ms |
| Final OpenPencil flat body | 27.7 ms | 593 ms | 693 ms |

The first visible bridge submission started around 550 ms in the shipped
film. A gap in the screencast around the onset means neither the exact
first visible tick nor the cause of the remaining offset can be inferred.
The same-Wasm test control changed only the small blur draw, and the final
flat paint reproduces its earlier captured onset without changing dwell
or skipping needed frame submissions. No renderer cache or global timing
change was made. These are Chrome capture receipts, never physical display
or GPU completion times.

## Product and accessibility regression

- Real CanvasKit ran wide/dark and narrow/light in both motion settings with
  zero duplicate rAF stamps in the 16 matched holds and pre-press windows
  after R63. Existing editor input and rollback are intact. Short retreat
  displays nothing. Both a fast press and a press after the tooltip reach
  the stage. Only one submit was needed for each reduced-motion stage
  entry and exit. Settled Deck, editor, post-leave and post-typing idle
  submitted zero frames. Normal-motion entry and exit now submit the
  needed envelope samples instead of a single reveal/hide paint. Legal
  standalone font completion paints remain, including a deliberately
  delayed font waking an idle CanvasKit surface in the R15 asset replay.
- The localized Play button uses the existing bridge button activation and
  existing presentation command. On Web, real Tab painted its focus ring,
  Tab left it, Shift+Tab returned, and Enter activated Play. Primary+Enter
  remains independently usable. Escape returned focus to Canvas, the
  next edit could be nudged and undone once, and actual input reached the
  editor palette. Chinese `开始放映` rendered on narrow Web. An interactive
  non-Deck document still uses `Preview`. Each product replay verified
  the original scratch source hash and unchanged modification time.
  A fresh daemon incremented the transport counter once by the end of the
  hover-only segment, before Play. That counter did not advance across the
  separate press or keyboard routes. Canonical content and the scratch
  bytes were unchanged. This is not a claim of zero transport notifications.
  [Keyboard focus](evidence/web-tab-focus.png) · [Localized Play](evidence/web-zh-narrow.png)
- R54 blank composition and offscreen B edit/Undo, R48 wrap/return, and
  the original R15 800 ms routed SVG/Shader/mask fixture still work. The
  three delivery R15 runs observed A replay and A→B at 50/50 each,
  stable B at 84/84 each, and B→A at 58/58, 59/59, 58/58. All three
  closed idles remained at zero. Final solo B hits the 0.80000001 s shader
  sample and the registered state/pixel checks pass.
- Actual Native Skia raster used the same fixtures, both widths at DPR 2,
  both themes and both motion settings. It painted the caret/body,
  exercised the native deadline chain and semantic focus/activation,
  and exited without changing the document. It is not a system window or
  a macOS/Windows physical input measurement. No OS or touchscreen parity
  is claimed.
  [Skia wide dark](evidence/skia-wide-dark.png) · [Skia narrow light](evidence/skia-narrow-light.png)

Rust receipts passed 1,577 editor-core, 2,139 editor-UI, 31 locale,
859 Web and 1,090 Native library tests (2 Native tests ignored), plus the
8-condition new Native Skia integration and 9 existing Deck integrations.
The 20 focused UI tests and all 8 Skia conditions reran after the final
flat-skin change. The Web-only build, locale stage, widget boundary and
duplication checks passed. No Jian, renderer, authored motion, document
format, export or remote changes were made. This round did not rerun
Save/cold reopen.
