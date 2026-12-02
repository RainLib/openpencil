# R203 · Shader Effect scalar ranges

Two fresh, signed-out Chrome runs at 1298 × 900 and 820 × 760 reproduced
the R202 clicks and also showed **absolute movement while captured**. This
is a synthetic rectangle and the reviewed ASCII Echo example. The existing
default-deny runner went offline before the probes. No account, assistant,
or provider response was delivered.

| Held Rows sequence | Down at 25% | Move to 65% | Move to 75% | Move to 237 px | Release |
| --- | --- | --- | --- | --- | --- |
| CDP moves with `button:'left', buttons:1` throughout | 45 | 98 | 111 | 140 | 140 |
| First move uses CDP default `button:'none'`, then `left` | 45 | 45 | 45 | 45 | 45 |
| First move `left`, later moves `none` | 45 | 98 | 98 | 98 | 98 |

The [R202 witness](../r202-shader-interaction/inspect-pen.mjs) omitted
`button:'left'` on the first held move. The new trusted event log shows
`lostpointercapture` **with `buttons === 1`** on that very move. Later
left moves cannot resume the old capture. With left throughout, the
capture survives until release. A separate press at 75% still displays
111. A true two-press numeric double-click preserved 111 and reached the
real Rows input. In the new runs the first numeric press itself focused
that input, and Tab advanced to Key. This is an absolute track, not
relative scrubbing or modifier-dependent stepping.

R202 also recorded 131 after a drag starting on the number. That mixed
press-and-move case is not evidence for a different track map or for a
plain numeric click overwriting the value.

The [receipt](pen-range-reference.json) records the rendered 238 px rows,
the measured 8 px left padding, the trusted input/capture events, and the
verified GLSL metadata. On each width, the model that matches all 40
sampled readouts is

```text
fraction = clamp((x - track.left - 8) / (track.width - 16), 0, 1)
step     = round(100 * fraction) / 100
value    = min + step * (max - min)
```

Using an 8 px inset but no normalized stops misses 18 of 40 readouts
on each width. A 7 or 9 px inset with the stops misses 10. For example,
Gain at 12 px is 0.08, and at 25% is 0.92. The observed Rows display is
whole numbers even though the verified source declares a float. The
corrected probe did not capture a serialized Pen value. The float
results below are OpenPencil's authored values from the fitted track,
not claims about Pen's storage.

| Pointer position | Rows display / authored float | Gain display | Source colour display |
| --- | --- | --- | --- |
| 25% | 45 / 44.52 | 0.92 | 0.23 |
| 50% | 78 / 78 | 2.00 | 0.50 |
| 65% | 98 / 97.84 | | |
| 75% | 111 / 111.48 | 3.08 | 0.77 |

## OpenPencil replay contract

Use the populated ASCII Echo fixture with a sibling effect and another
layer, as in the [R199 authoring replay](../r199-shader-authoring/replay.mjs).
Measure the range rectangle from the Shader dialog's left edge plus 13 px,
width 238 px, and the relevant AX textbox's vertical midpoint. The textbox
bounds cover the number, not the full track. With R202's unscrolled ASCII
card, the Rows track starts at `(814,493)` wide or `(336,355)` compact.
Gain and Source colour center y coordinates are `569,865` wide and
`431,727` compact.

1. On Rows, use trusted down at 25% and read before moving. The canvas
   preview and AX value reflect about `44.52`, with no text draft and no
   authored change yet. Move through 65% and 75% with the primary button
   held. With the existing CDP helper use
   `b.move(point, {button:'left', buttons:1})` for **every** held move.
   Release after 75%. Compare the whole authored fixture, allowing only
   the active effect's `u_rows` to become about `111.48`.
2. Undo once and redo once with the card still open. Expect the original
   `68.08` and then `111.48`. Press-and-release at the same 75% again and
   confirm no extra undo edge. The program, sampler, sibling uniform
   values, sibling effects and other layer must compare unchanged.
3. Double-click the current AX number's center with two actual presses.
   On Web this means count 1 then 2, not a single synthetic count-2 down.
   The number can also enter text on the first press, as in the corrected
   witness. Verify the precise draft contains `111.48`. With the
   pointer-selected row focused, Enter also opens its exact draft.
   Replace the draft with `42.75125`, Tab to Key, and check the persisted
   float (tolerance `0.00001`). Enter commits a draft and Escape discards
   it. AX Focus/Click and Shift+Tab reach the same text controls, without
   computing a pointer value.
4. At each width, click Gain and Source colour at the horizontal midpoint.
   The resting labels show `2.00` and `0.50`. Confirm the compact Source
   colour hit still belongs to the card above the composer. Check that
   ordinary non-ranged fields remain single-click text inputs.

## Integrated product verification

All four focused shared tests passed. The staged production package
replayed 1298 × 900 and 820 × 760 at DPR 2 through real Chrome pointer
and text input. Both showed 44.52, 97.84 and 111.48 during the held drag
while the authored file stayed unchanged. Release wrote 111.48. A
repeated click at that stop added no extra history, and one Undo
restored 68.08. The actual input received 42.75125, Tab committed it,
and one Undo restored 111.48 without changing the sibling effect,
layer or shader. The Gain and Source colour midpoint cases also passed,
including compact at `(455,727)` over the composer.

The same package passed the previous authoring save/reopen flow and
the cold compact replay generated no shader-source request. Native
Skia rendered the saved ASCII Echo paper color `[0,74,37]`. This is
not a native-window pointer test. The unchanged production gate passed
at 6,289,046 gzip bytes and zero `env.*` imports.
[Package measurement](web-english-headroom.md) ·
[Product receipt](product-receipt.json) ·
[Held preview](wide-held.png) · [Precise compact edit](compact-precise.png).

```sh
node docs/testing/r199-shader-authoring/replay.mjs \
  target/op-range target/web-package-build target/debug/op-host-web-server \
  --parameters target/debug/openpencil-desktop --anchors --ranges
```

## Reproduce the Pen evidence

```sh
ref=docs/testing/r196-pen-shader-card
out=$(mktemp -d)
node "$ref/replay.mjs" "$PWD" "$out/wide" wide reviewed-static "$ref/verified-assets.json" range-input
node "$ref/replay.mjs" "$PWD" "$out/compact" compact reviewed-static "$ref/verified-assets.json" range-input
node docs/testing/r203-shader-range/analyze-pen.mjs "$out/wide/receipt.json" "$out/compact/receipt.json"
```
