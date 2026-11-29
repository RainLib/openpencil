# R262 · Closed contour alignment and side-fitted rectangles

The same 45 × 29 closed R258 Path was measured in Pen with Weight 4,
Miter, and Dash 13 / Gap 8. Inside and Outside move the stroke across the
contour while preserving the longitudinal cadence. These are **closed**
Path measurements. The R261 open Path intentionally paints all Positions
identically.

[Closed Path measurements](reference/path/receipt.json) ·
[Outside Round paint](reference/path/canvas-round-outside.png) ·
[Independent Chromium comparison](oracle-receipt.json)

## Independent construction tests

The trusted screenshots used the same disposable guest access as R259,
with no admitted requests after freeze. The separate replay opens
hand-constructed SVG in Chromium and samples exact purple pixels within
three RGB channel values. It tests the same full 130 × 98 physical crop,
including the path's corners. The source geometry is a rectangle drawn
using a closed SVG Path, not a native Rectangle.

| Construction | Measured conclusion |
| --- | --- |
| Offset the entire dashed centerline and keep its original width | Loses 48 inside Butt corner pixels. Also misses 69 pixels with Round in Center itself because a seam-spanning short dash changes cap/join coverage. |
| Paint twice-width around the original centerline, then clip to the requested side | Matches all 1,376 Inside Butt and all 1,664 Outside Butt pixels, with no extras. With Round, it adds 260 Inside and 322 Outside pixels. The round cap must not be doubled. |
| Clip a twice-width Butt stem and add fixed-radius translated Round caps | Matches Center and Inside Round exactly, including all corners. Outside matches all straight pixels and misses 17 at the two left corner seams, with no extra pixels. |

A second local row probe confirms that the isolated top Round dash's
eight exact-colour physical rows are translated by exactly four physical
pixels for Inside / Outside. The profile of the cap itself is unchanged.
The remaining 17 Outside Round pixels are outside the original fill at
the neighbouring left edge and do not justify changing all straight caps.
This is a vector construction comparison, not a product implementation.

For a renderer, the reusable split is the original contour and dash
measure, the aligned clipped stem, and a shaped cap at each true dash
endpoint. Open contours and Center must retain their existing placement.
At compound closed contours, determine the interior from the fill rule
before applying alignment. Seam endpoints, concave joins, clip bounds
and alpha compositing still need explicit verification. A single doubled
Round stroke cannot meet this contract.

## R264 · Square caps and Stroke plus

The same shape's Square cap profiles also translate exactly on the four
straight edges. A doubled Butt stem with fixed-size tangent extensions
matched Center and Inside Square exactly. It added 64 Outside pixels at
the lower-left corner, so that corner still needs a separate rule.

Stroke plus on an already-stroked Path inserted a **black 20% paint row**
above the original purple paint. No second Weight, Style or Position
block appeared. Editing the top paint to green changed only the 2,368
existing stroke pixels. The two Undo commands restored the exact previous
RGB crops. This establishes a shared geometry with multiple paint rows,
not multiple independently weighted strokes.
[Pen paint-stack Inspector](reference/pen-stroke-plus.png) ·
[Square and paint-stack receipt](reference/r264-receipt.json)

## Independent Rectangle behavior

An actual Pen Rectangle with Weight 6, Miter, Butt and 17 / 10 uses
five by three intervals between corner centers at 137 × 91 and six by
four at 154 × 103. Opposite sides match. At Radius 13 on the 154 × 103
shape, the measured horizontal and vertical pitches are 29.67 and
24.50 CSS pixels, consistent with fitting each side between adjacent
arc midpoints. The Inspector's Edit sides individually controls are
weights, not a dash fitting toggle. [Rectangle measurement summary](reference/rectangle.json)

Imported SVG with its own continuous phase must remain an independent
behavior. Do not infer support for all rounded, asymmetrically weighted
and multi-interval patterns from these two boxes.

## Reproduce

```sh
node docs/testing/r262-closed-strokes/offset-oracle.mjs
```

The replay opens no external URL, makes no Rust build, and leaves
measurements and oracle captures in the fixed evidence directory.
