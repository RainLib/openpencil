# Inner Shadow reference

Pen's Effects + menu offers a separate Inner Shadow action. Choosing it
creates the effect, selects its row and opens the settings alongside the
Inspector. The public drawing guide distinguishes the inset on top of
the fill from the outer drop shadow. [Pen's effect guide](https://docs.pen.dev/core-concepts/drawing-and-editing#fill-stroke-and-effects).

The fresh signed-out browser was at 1298 × 900 CSS px and 2×. Before any
edit it went offline after 48 public-asset GETs. It created one 232 × 200
Rectangle, selected Inner Shadow using trusted pointer events and read
the open settings from the UI, with no existing design or signed-in
account involved.

| Observed item | Actual setting |
| --- | --- |
| Settings popover | x 802, y 620.5, w 262, h 157 CSS px |
| Color and opacity | 000000 at 25% |
| Offset | X 0, Y 4 |
| Blur | 4 |
| Spread control | Not shown |

The grey interior remained RGB 204/204/204 away from the shadow. Its
upper inner edge was 171/171/171 at the recorded sample. The point
outside the left edge stayed on the dark canvas. This measures a new
plain rectangle at 100%, not grouped nodes, mixed shaders or text.

[Before the effect](pen-before.png) · [After, including the real settings](pen-after.png) ·
[Measurements](reference.json).

In the existing OpenPencil implementation, loaded SVG paths could
paint inset shadows, while ordinary rectangular and elliptic geometry
could drop them. The Effects + menu also lacked the separate choice.
R177 and R179 track the renderer and authoring changes independently.
This document is reference evidence, not a claim that the two
applications already produce the same pixels or popup interactions.

```sh
node docs/testing/r178-inner-shadow/pen.mjs target/pen-alignment-workspace/r178-pen-shadow
```
