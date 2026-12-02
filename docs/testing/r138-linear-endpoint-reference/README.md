# R138 · Pen Linear endpoint snapping

At 100% on the imported 68 × 22 Path, either white endpoint snapped its
**Y** to the top, middle or bottom of the Path when the pointer was
4.75 CSS px away. At 5 CSS px it landed freely. Turning off the actual
**Snap to objects** checkbox removed the sampled landings. This result
held at **1100 × 760** and **760 × 760**, both DPR 2.

[Raw Copy fills and trusted event routes](reference.json) ·
[Boundary crops](boundary.png) · [Ownership crops](ownership.png)

## Readback against trusted motion

All coordinates below are Path-local CSS px, with positive Y down.
The R122 fixture remained a selected, untransformed Path at
`X 22 / Y 98 / W 68 / H 22`. The initial white start was `(0,0)` and
end `(68,0)`. Inside each disposable tab, the actual canvas **Copy**
menu emitted the rich clipboard item. Its decoded Path packet retains
the raw Linear `rotation`, normalized `center` and `size.height` as
doubles. Endpoints below are reconstructed from that packet, not from
the requested CDP coordinates or the screen crop. The evidence also
stores the actual trusted `pointermove` and `pointerup` CSS positions.
[Original fixture](../r122-svg-import-reference/r122-editable-import.svg) ·
[R135 geometry and reconstruction](../r135-gradient-handles/README.md)

The first probes reproduced R135 on both widths. End pointer
`(86,19)` landed at `(86,22)`, while `(86,31)` landed freely.
Start `(-17,-15)` landed freely. All rows below were then checked for
**both** grips and **both** viewports, using X = **86** for end and
X = **−17** for start. Both X values stayed outside the Path. The
dragged X matched the pointer and the untouched white grip stayed put.

| Horizontal landmark | Pointer side | Trusted Y → landed Y at 4.75 CSS px | Trusted Y → landed Y at 5 CSS px |
| --- | --- | ---: | ---: |
| Top `0` | Above | `−4.75 → 0` | `−5 → −5` |
| Top `0` | Below | `4.75 → 0` | `5 → 5` |
| Center `11` | Above | `6.25 → 11` | `6 → 6` |
| Center `11` | Below | `15.75 → 11` | `16 → 16` |
| Bottom `22` | Above | `17.25 → 22` | `17 → 17` |
| Bottom `22` | Below | `26.75 → 22` | `27 → 27` |

The coarse edge sweep also caught `8 → 11` and `14 → 11`. The
separate center run distinguishes that third landing from an overly
wide edge snap. For the end grip approaching the bottom from below
after passing through `(86,29)`, the same `17.25 → 22` and
`17 → 17` pair held. That reverse route was tested at both widths.
This is a 0.25 CSS px bracket, consistent with a **strict < 5 CSS px**
test on these Y landmarks, not a measured global radius or a proof
about untested fractions between 4.75 and 5.

The boundary crop is unscaled DPR2. In each row, left is the initial
guide, middle is the snapped trial and right is the freely landed
trial. The wide row uses end `Y 17.25 / 17`. The narrow row uses
start `Y 4.75 / 5`.

## What gates the landing

- The real blank-canvas **Settings** menu showed **Show pixel grid**,
  **Snap to pixel grid** and **Snap to objects** checked. Only
  **Snap to objects** was turned off. At both widths, end Y
  `19 / 23 / 31` and start Y `1 / −3` landed exactly at the pointer.
  The separate center run also went free at end Y `6.25` and start Y
  `15.75`. Pixel snap stayed checked even at those fractional Y values.
- After restoring the checkbox, held **Shift** did not change the
  end-grip packets at Y `19 / 31 / 3`. The keydown and Shift flag on
  each actual drag event are in the receipt. No other modifier or
  pixel-snap toggle was tested.

## Ownership and the tilted stops

The white midpoint still advertised the default cursor. Its press and
drag from `(34,0)` to `(47,21)` deselected the Path and closed Linear,
and reselection and Copy returned the original fill exactly. No Undo
was sent for that no-edit control. In every actual endpoint edit the
same Path stayed selected, with unchanged geometry and unchanged
`#08bb68 @ 0` and `#d92bfc @ 1` stops. One Undo restored the exact
baseline before the next gesture.

The new held-Escape probe first put start at `(-17,-15)`, then sent
Escape **before** mouseup. Escape closed the editor and kept the
selected Path and current paint. Six additional trusted pointer moves
with the button still down continued to `(-30,-25)`, where mouseup
landed. They did not move either grip any further. The resulting Copy
matched the separate `(-17,-15)` free drag exactly, and one Undo
restored the baseline. This measures ownership after Escape, in
addition to R135’s proof that the applied pose survives Escape.

With the tilted guide still open, differencing the authored stop-color
pixels against the closed editor at the **same** pose located the
colored grip interiors. Both widths gave the same DPR2 estimates.

| White end after edit | Green grip center | Magenta grip center |
| --- | ---: | ---: |
| `(86,22)` | `(−4.25,17.25)` | `(81.75,39.25)` |
| `(86,31)` | `(−6.25,16.75)` | `(79.75,47.75)` |

These are within 0.22 CSS px per axis of offsetting each white endpoint
by 18 CSS px along the downward perpendicular to the **screen** guide,
consistent with the baseline offsets `(0,18)` and `(68,18)`. This
locates the colors visually. It does not measure rotated stop hit
slop or a drag on a colored grip. The ownership crop columns show the
free tilted end, held start, Escape while held, additional movement
while held, then the no-edit midpoint release. Rows are wide and narrow.

The implementation supported here is limited to this Linear endpoint
owner. Gate the measured top, center and bottom Y alignment
on object snapping. Keep unclaimed coordinates and the opposite grip,
do not edit stops, and end an active gesture on Escape without reverting
the pose already applied or accepting later held moves. This witness
does not establish X snapping, eligible candidates from other layers,
angle-constraining modifiers, other zooms, transformed or overlapping
selection, or other gradient kinds. The colored grip offset is a
screen overlay measurement, not a change to R135’s normalized-box
paint model.

## Reproduce

~~~sh
OUT="$(mktemp -d /tmp/op-r138.XXXXXX)"
node docs/testing/r138-linear-endpoint-reference/probe.mjs "$OUT/full" both full
node docs/testing/r138-linear-endpoint-reference/probe.mjs "$OUT/landmarks" both landmarks
node docs/testing/r138-linear-endpoint-reference/summarize.mjs "$OUT/full" "$OUT/landmarks" "$OUT/compact"
~~~

All four disposable guests ran in Chrome 158.0.8127.37. Each boot used
the R135 same-origin public-asset allowlist, then went offline before
the trusted SVG file chooser events. The combined verifier checked
**164** actual drag/Copy trials, all sixteen edge brackets, and zero
delivered app or provider requests. The source screenshots and verbose
receipts stay in the scratch output. No existing Pen design, OS
clipboard, local product build, shared preview or native runtime was
used. A changed public Pen release can legitimately fail the comparison.
