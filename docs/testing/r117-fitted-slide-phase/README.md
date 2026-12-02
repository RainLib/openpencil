# R117 · Which clock predicts Escape after a fitted reselect?

[R113](../r113-fitted-slide-escape/README.md) (`fb4209b13`) held C's starting
fit constant and saw earlier Escape inputs keep it while later ones
revealed it near 210–219 ms, on both mouse-event stamps and DOM listener
times. R117 varies the page's frame opportunities around that tail rather
than adding more neighboring delays.

**Escape outcomes shifted with delivery phase, but the observed frame
clocks did not yield a portable rule.** On unperturbed lanes, releasing
just after a callback revealed C in 17/18 boundary cases, versus 11/18
with the late release gate. A frame-span cutoff fit the wide unperturbed
lane exactly and then missed 4–5 of 18 trials at the other width. Neither
a fixed elapsed timer nor an observer-frame counter explains this capture.
No product code changed.

## What moved and what didn't

The complete capture used Chrome 158.0.8127.37 and Pen
`page-de931e5f62c3b46b.js`. No named toast appeared. All 144 trials were
retained and all reached a known endpoint. The two main comparison
endpoints clear selection. The quiet click retains C and moves none of its
four measured fill edges between the screenshots.

| Viewport, DPR 2 | Resting Escape, 12/12 total | Immediate fitted reselect, 12/12 total |
| --- | --- | --- |
| 1298 × 1029 wide | `[478.5, 371, 1029, 657.5]` | `[478.5, 312, 1258, 717]` |
| 820 × 900 narrow | `[478.5, 431.5, 551, 469]` | `[478, 371.5, 779.5, 528.5]` |

Coordinates are `[left, top, right, bottom]` in CSS pixels. Immediate
Escapes were actually delivered 1.2–2.1 ms after release. The 12 quiet
clicks stayed fitted and selected. The 108 boundary trials delivered Escape
206.2–221.6 ms after release and split 93 reveals versus 15 keeps.

## The phase intervention and its limits

| View | Main-thread condition | Reveal after front / back release (9 each) | Median largest rAF stamp gap / callback entry gap |
| --- | --- | --- | --- |
| Wide | Normal | 9 / 6 | 16.8 / 20.4 ms |
| Wide | Mid gap | 8 / 9 | 33.25 / 44.15 ms |
| Wide | Tail gap | 8 / 8 | 16.8 / 39.6 ms |
| Narrow | Normal | 8 / 5 | 16.7 / 22.1 ms |
| Narrow | Mid gap | 8 / 8 | 33.3 / 46.05 ms |
| Narrow | Tail gap | 9 / 7 | 16.8 / 39.85 ms |

Under normal scheduling, front release landed a median 1.0–1.2 ms after
the previous callback versus 10.7–13.3 ms for back. The median time to
the next callback was 15.2–15.9 ms versus 4.7–6.4 ms. The front group's
median event-stamp delay to Escape was slightly longer in both widths.

- In normal wide delivery, a back release kept at 217.0 ms by event stamp
  and 219.1 ms by listener entry. Its front counterpart revealed at
  218.2 and 222.2 ms. The first observed post-click callback was 1.4 ms
  from release for the keep and 17.8 ms for the reveal. Normal narrow
  also kept at 214.4 / 217.5 ms and revealed at 216.4 / 218.5 ms,
  despite **13 observer callbacks in both cases**.
- The pause produced a callback-entry gap over 30 ms in all 72 perturbed
  boundary trials and in none of the 36 normal trials. The timestamp gap
  exceeded 30 ms in only 26 of those 72 trials. For example, wide
  `boundary-tail-front-211-0` briefly queued callbacks. Two stamps 16.7 ms
  apart were actually delivered just 0.5 ms apart after the pause.
- For the release phase comparison, 27 of 54 preset pairs agreed within
  1.5 ms on **both** raw clocks. Seven of these changed outcome (four
  reveals became keeps, three keeps became reveals). The mid and tail
  comparisons against normal had 12 and 11 pairs meeting that same clock
  criterion, with zero and one flip respectively. This cross-check
  supports a scheduling-sensitive tail without identifying which operation
  retires the fit. The full scoring below counts all boundary cases.

## Can a cutoff transfer?

Each diagnostic family predicts reveal below a single cutoff. Counts are
disagreements. Pooled fits use all 108 boundary trials and are descriptive.
The viewport check fits only wide normal and holds out narrow normal.
The renderer-gap check fits both normal lanes and holds out both gap
conditions. Ranges preserve ties between equally good training cutoffs.

| Clock supplied to the cutoff | Pooled misses / 108 | Wide normal train / 18 | Narrow normal held out / 18 | Mid / tail held out (36 each) |
| --- | ---: | ---: | ---: | ---: |
| Mouseup to Escape, event stamps | 12 | 1 | 3 | 4 / 4 |
| Mouseup to Escape, listener entries | 11 | 1 | 3–4 | 3–5 / 3–4 |
| First rAF stamp to Escape stamp | 10 | 0 | 5–6 | 3–8 / 2–6 |
| First callback entry to Escape entry | 10 | 0 | 4–5 | 7 / 4 |
| Mouseup stamp to last pre-Escape rAF stamp | 10 | 0 | 3 | 3 / 4 |
| First to last pre-Escape rAF stamp | 9 | 0 | 4–5 | 2 / 3 |
| Number of post-click callbacks before Escape | 10 | 0 | 4 | 3 / 3 |

Always predicting reveal misses 15. Frame span improves the pooled fit
and makes fewer mid-gap errors than either raw clock, but its failure on
the narrow normal holdout prevents using it as a transition rule. A constant
cutoff on either raw clock, a single tested frame-relative cutoff, and an
observer callback count are ruled out as exact descriptions of this
capture. The largest remaining confound is which internal Pen callback or other task actually
retires the fit and how that task is ordered against input on the same
main thread. The pause delays both, and an observer rAF stamp can be stale
at actual delivery. This measures neither Pen's private clock nor a canvas
commit or a second physical refresh rate.

## Design

The fixed [R69 A/C/B deck](../r48-deck-fallback/east.op) is drawn through
Pen's real tools in fresh headless Chrome profiles. The public blank editor
boots anonymously, is checked for no existing layers, and goes offline
before authoring. Each viewport gets its own profile. The personal document
and OpenPencil previews are not used.

- Each block crosses three requested delays (206, 211 and 216 ms), two
  release phases and three independently assigned main-thread conditions.
  Three blocks are deterministically shuffled within each viewport. All
  108 boundary trials are counted, even if delivery slips from its request.
- For front and back, trusted down/up are sent just after a page rAF gate or
  after a further 9 ms. The key gate targets the trusted release event stamp
  plus the requested delay. CDP then sends a real Escape without injecting
  an event timestamp. The phase labels are assignments, not observed phase.
- Normal adds no pause. Mid and tail each run one bounded 37 ms task in
  the scratch renderer, scheduled at about 92 or 169 ms from the release.
  This creates missed callback opportunities at two different points without
  replacing page clocks, wrapping Pen's callbacks or changing refresh rate.
  For idle controls the pause is relative to the gate, since there is no click.
- Two idle Escape, two quiet C-click-without-Escape and two immediate
  reselect/Escape controls are interleaved per viewport and condition. Idle
  Escape has no new click once the seed is fitted. The quiet control checks
  the starting and settled board rather than claiming an absence of frames.

Each row retains actual trusted down/up/click and Escape down/up, the event
stamps and capture-entry times, row selection and focus, and the gate times.
Nearby page rAF samples pair the callback's supplied timestamp with its
actual entry time. The optional stall record gives requested, entered and
finished times. These timestamps share the scratch page's performance
clock and are relative to each trial's `base` in the [compact receipt](receipt.json).
The rAF observer sees callbacks, not which internal operation Pen performs
on them or whether any corresponding canvas frame is presented.

Full DPR 2 PNG screenshots of each endpoint are measured with the same R69
opaque-fill extractor as R113. The shared visible area separates selection
ink or uncovered Inspector pixels from a camera move. A reveal must reach
the independently known R113 unreserved endpoint, and a kept Escape must
match the settled endpoint and preserve the shared-area bounds within
1.5 CSS px. Zoom labels are not used. The receipt carries the PNG SHA-256,
crop bounds, fitted and final board bounds, common-area bounds and any
recognized font toast from the screenshot reads. The full PNGs stay in the
scratch replay output.

## Reproduce

Run from this checkout with Node and the existing Chrome binary. Use a new
scratch directory for each replay. The first analysis command verifies the
actual PNGs and emits the compact receipt. The second computes the tables
from the receipt, so it can also be used on the checked-in capture without a
browser. Fresh runs reproduce the design, not the browser's scheduling.

```sh
r69=docs/testing/r69-slides-framing
r117=docs/testing/r117-fitted-slide-phase
root="$(mktemp -d "${TMPDIR:-/tmp}/pen-r117.XXXXXX")"
for size in wide narrow; do
  node "$r69/pen-reference.mjs" "$root/$size" "$size" original --r117
done
node "$r117/analyze.mjs" --capture "$root" > "$root/receipt.json"
node "$r117/analyze.mjs" "$root/receipt.json"
node "$r117/analyze.mjs" "$r117/receipt.json"
```
