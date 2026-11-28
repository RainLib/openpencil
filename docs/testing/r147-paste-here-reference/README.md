# R147 · Pen blank-canvas Paste here

Pen anchors the pasted bounds' **top-left at the original right-click point**.
It inserts at the front of the page root, not in a previously selected
Frame. In a two-shape copy it moves both shapes by one offset, and the
frontmost order is the reverse of the copied payload order in both
selection orders tested. The supplied OpenPencil predecessor only showed
**Settings** at the same blank points.

[Wide receipt](pen-1298.json) · [Compact receipt](pen-760.json) ·
[OpenPencil predecessor receipt](openpencil-baseline.json) ·
[Rust seams and acceptance plan](implementation.md) ·
[Product change and operator checks](product.md)

## Blank menu and empty clipboard

At **1298 × 1029** and **760 × 760** CSS px, dark, DPR 2, the blank canvas
opened a 160 × 73 CSS px menu. It has a 4 px inset, a 152 × 28 px **Paste here**
row first, then a 9 px group gap and a 28 px **Settings** row. The ordinary
menu origin is (click X + 2, click Y − 5). At 760 the second target
(662, 585) put the menu at (500, 580), entirely to the left with a 2 px
gap to the pointer. The mouse activation itself was at (580, 598). That
position did not determine the paste point.

Idle paint was RGB (39, 39, 42) with text (244, 244, 245). Hover was
(59, 130, 246) with white text, the highlighted row, and AX focus on
`menuitem` **Paste here**. Focus was on the menu before hover. The row
was **enabled even with an empty clipboard**, with no disabled DOM or AX
state in either tested condition. A trusted click read the empty
page-local clipboard once, inserted nothing, closed the menu, and
left focus on `BODY`. A distinct disabled appearance was not observed.

[Idle crop](pen-1298-empty-idle.png) · [Hover crop](pen-1298-empty-hover.png) ·
[Compact left-flipped hover crop](pen-760-left-flip.png)

## Placement, selection and history

A true canvas **Copy** of a drawn 74 × 46 Rectangle provided the source
node. The unselected source ink and its authored position independently
registered the pre-paste camera at 100%. The same ruler pixels and zoom
remained after paste. All coordinates below are CSS or document pixels
as labeled. B was outside the Frame selected from Layers immediately
before the secondary press.

| View, camera origin in CSS px | Right-click A → pasted document X/Y | Right-click B → pasted document X/Y |
| --- | --- | --- |
| 1298 × 1029, (675, 514.5) | (724, 408) → (49, −106.5) | (930, 778) → (255, 263.5) |
| 760 × 760, (406, 380) | (501, 422) → (95, 42) | (662, 585) → (256, 205) |

Both B right-clicks cleared the Frame selection before the row was
activated. The clones were level-1 page children above all prior rows,
with fresh IDs and no Frame parent. The difference B − A was exactly
(206, 370) wide and (161, 163) compact, the difference in click positions.
The copied shape's centre would differ by (37, 23), which rules it out
as the anchor. [Compact artwork after B](pen-760-offset-artwork.png)

At 1298, trusted Shift-click selected two differently sized root
Rectangles. Their old positions were A (−171, −286) and B (−33, −318).
The click at (791, 529) mapped to (116, 14.5). This became the pasted
union's top-left, while A landed at (116, 46.5) and B at (254, 14.5).
Neither individual origin was the click. The (138, −32) separation
survived. The wide reverse-order trial used a different point and
again preserved the same separation. The A/B payload yielded B′/A′
frontmost first, and the B/A payload yielded A′/B′. Each pasted row's
identity was read individually to establish that order rather than
inferring it from the selected Copy order. [Two selected clones](pen-1298-multi-artwork.png)

In all seven populated trials the settled menu was closed and focus
was back on `BODY`. The selected IDs are from the actual selected
Copy carrier, not DOM row indexes. The original shapes were separately
copied while the clones still existed and matched their initial wire
exactly. The clones were reselected before one Cmd+Z, which removed
the entire paste batch, restored the original outline, and left no
selected rows.

One wide **right-click → ArrowDown → Enter** trial focused Paste here
and used that right-click, (798, 860), to place at (123, 345.5).
This does not establish a keyboard-only context opener or Cmd+V
placement. The similarly named row in the nonblank node menu was not
activated. Layers Paste in R45/R49/R53 is a separate route.

## Replay and limits

Chrome 158.0.8127.37 used two fresh signed-out profiles and drawn scratch
artwork. The R135-style public boot allowlist admitted 48 public asset
GETs and denied 15 attempts per recorded profile. All network was frozen
before gestures. Only the edited page's own real rich Copy was stored
and read in memory. Browser permission prompts and the host clipboard
were not tested or accessed. No user document, sign-in, or private
Pen API was opened. Only the measured viewports, 100% zoom, root plain
Rectangles and outside-frame blank hit are established.

```sh
DIR=docs/testing/r147-paste-here-reference
OUT="$(mktemp -d /tmp/op-r147-replay.XXXXXX)"
node "$DIR/pen.mjs" "$OUT/pen"
node --test "$DIR/oracle.test.mjs"
node "$DIR/openpencil.mjs" "$OUT/baseline" "$PACKAGE" "$WEB_SERVER" baseline
node "$DIR/openpencil.mjs" "$OUT/candidate" "$PACKAGE" "$WEB_SERVER" candidate
```

The baseline mode ran against the existing, unmodified Web package at
both widths on fresh loopback ports. Its 160.40625 × 36 Canvas menu had
only Settings and no document change. Candidate mode is the target
for a future implementation and is expected to fail on that package.
The original reference capture made no product, build or shared preview changes.
