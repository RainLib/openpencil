# R113 · Escape after reselecting a fitted slide

Pen distinguishes a fresh click on the already-selected, fitted C from
ordinary Escape. A completed reselect alone leaves the board stationary.
Escape soon after that click clears the selection and fits C into the work area
without the Inspector. Opening the same work area with a resting Escape
leaves the old fit in place. The pinned OpenPencil baseline clears in place
in both cases.

The near-boundary measurements do not identify an exact expiry from the
delivered input times. This change records the difference without adding
an Escape timer or altering the Rust camera, either host, or frame scheduling.

## Observed difference

Both endpoints below have an empty selection. Clearing the selection
exposes the Inspector area in both cases, but only the reselect case changes
the board bounds in Pen. Coordinates are `[left, top, right, bottom]` in CSS px.

| View | Pen resting Escape | Pen fitted click, then Escape | Pinned OpenPencil fitted click, then Escape |
| --- | --- | --- | --- |
| Wide | `[478.5, 371, 1029, 657.5]` | `[478.5, 312, 1258, 717]` at 1.4–1.6 ms | `[478, 371.5, 1029, 657.5]` at 3.5–3.8 ms |
| Narrow | `[478.5, 431.5, 551, 469]` | `[478, 371.5, 779.5, 528.5]` at 1.8–2.3 ms | `[478, 431.5, 551, 468.5]` at 4.0–4.4 ms |

[Wide Pen](evidence/pen-wide.png) · [Narrow Pen](evidence/pen-narrow.png) ·
[Wide OpenPencil](evidence/product-wide.png) · [Narrow OpenPencil](evidence/product-narrow.png)

- The fully fitted click alone kept all four colored edges exactly in place.
  Separate screencasts also show no board movement before Escape at about
  104 ms. Only after Escape did C move, with the first detectable difference
  over 3 CSS px about 38–39 ms later. With Escape at 202–205 ms, the first
  sample over that motion threshold already matched the unreserved endpoint
  within 3 px. These are optical samples, not exact transition endpoints.
- Authentic pan and pinch moved C before the refit. Escape about 100 ms after
  reselecting panned C reached the same unreserved endpoint as the early
  fitted C case. Without those inputs, an immediate click on a **different**
  card, B, instead kept C's old pose on both products. Around 100 ms later,
  Escape could finish in B's unreserved fit. This rules out a blanket policy
  based on any Slides click or on the Inspector disappearing.
- All broad Pen reselects through about 208 ms revealed C. The samples around
  227 ms and above in that sweep stayed fitted. The tighter sweep includes a
  kept result at 216.1 ms and a reveal at 217.6 ms in the wide view, and a
  kept result at 218.2 ms and a reveal at 218.8 ms in the narrow view. These
  outcomes were separated by the full reveal geometry, not by a one-pixel
  decision. The offline `Failed to load font “Inter”` toast appeared in some
  early captures but did not obscure a measured board. It was not used to
  drop any trial. All 232 Pen trials are retained.
- With no toast visible in 32 further trials per view, wide kept at 209.5 ms
  and revealed at 213.9 ms. Narrow kept at 209.9 ms and revealed at 217.1 ms.
  Both reversals also hold when timed from the DOM capture listeners rather
  than the event timestamps (211.6 versus 216.7 ms, 212.3 versus 220.9 ms).
  A single cutoff on either measured clock cannot separate the outcomes.

The before/after product pin compared the copied package, both private HTTP
origins, and static bytes from 4310 against each other at the start and end
of each replay. All 12 pinned routes were loaded by fresh Chrome. The Wasm
SHA-256 begins `d056a968d866`. This identifies the 14:51–14:52 UTC capture on
2026-11-28, not whatever the preview serves later. The raw receipts also show
CanvasKit WebGL2, and the replay checks the scratch document bytes and author
data remained unchanged. No commands were sent to the preview document.
[Wide pin](evidence/product-wide-pin.json) · [Narrow pin](evidence/product-narrow-pin.json)

Next, isolate whether the ambiguous tail follows an event or frame phase
that can be observed independently of the camera pose. At these sizes,
using the R73 moving-fit duration as a stationary Escape timer would
classify some real, unobscured Pen results incorrectly. No Rust build or
host regression run was performed for this evidence-only change.
[Per-trial bounds and film](evidence/analysis.json) · [Raw receipts](evidence/receipts.tar.gz)

## Method

The browser replays trusted pointer and key actions using CDP, with no
supplied timestamps and no simulated DOM clicks. Wide is 1298 × 1029 CSS px,
narrow is 820 × 900, both at DPR 2. Each Pen lane uses a new Chrome profile.
It bootstraps only the public anonymous empty editor, checks that no layers
exist, and goes offline before drawing the [R69 A/C/B deck](../r48-deck-fallback/east.op).
Selection is read from the actual ARIA rows before release, at key delivery
and when settled. Neither the personal app nor the personal document is used.

The regular and fine sweeps use separate full-resolution compositor PNGs
for before and after. The analyzer reads solid fill pixels in the common
editor area to distinguish selection ink or newly exposed area from a changed
pose. It compares the reveal endpoints with the authored shape and R69 fit
geometry. The zoom labels in the receipt are corroboration, not input to the
pixel classification. The separate film lanes also record Chrome screencast
frames on the same timestamp basis as the inputs. These samples describe
visible CSS-pixel bounds, not Pen's private animation state or display timing.

## Reproduce without a build

From the checkout, use Node with WebSocket and the existing Chrome binary.
Use new output directories for the disposable profiles. Only the optional
product step needs an existing package and daemon.

```sh
r69=docs/testing/r69-slides-framing
r113=docs/testing/r113-fitted-slide-escape
root=target/r113-replay
mkdir -p "$root"
for size in wide narrow; do
  node "$r69/pen-reference.mjs" "$root/pen-$size" "$size" original --r113
  for profile in boundary fine film; do
    R113_PROFILE="$profile" node "$r69/pen-reference.mjs" \
      "$root/pen-$profile-$size" "$size" original --r113
  done
done
```

The product fixture and daemon configuration are disposable. Use a frozen
directory of existing wasm-bindgen outputs. The preview, if specified, gets
only static GETs. A changed or mismatched package fails the pin, and the
analyzer will not pass that lane off as a verified baseline. For an archived
package, omit the live origin and use the recorded SHA.

```sh
export OPENPENCIL_REPLAY_DAEMON=/absolute/path/to/existing/op-host-web-server
export R113_EXPECT_WASM=d056a968d866f5c277158141571ca17125b755913b15bf2c44add209d6fca281
# Optional, only while that exact package is served at 4310.
# export R113_PREVIEW_ORIGIN=http://127.0.0.1:4310
for size in wide narrow; do
  node "$r69/product-replay.mjs" /absolute/path/to/frozen/pkg \
    "$root/product-$size" "$size" original before --r113
done
node "$r113/analyze.mjs" "$root" > "$root/analysis.json"
```

The following requires neither browser nor daemon. The archive holds
event logs, unedited screenshot bytes and asset-pin receipts, without the
profiles. Repeated identical PNGs are stored as hard links.

```sh
mkdir -p "$root/extracted"
tar -xzf "$r113/evidence/receipts.tar.gz" -C "$root/extracted"
node "$r113/analyze.mjs" "$root/extracted" > "$root/recomputed.json"
cmp "$root/recomputed.json" "$r113/evidence/analysis.json"
node --test "$r113/receipt.test.mjs"
```
