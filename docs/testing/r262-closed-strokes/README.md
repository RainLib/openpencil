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
matched Center and Inside Square exactly. Pen paints 64 additional
Outside pixels at the lower-left corner, so that corner still needs a
separate rule.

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

## Product implementation and native verification

The shared editor now exposes Position on eligible closed Paths. Both
hosts use the same authored contour and dash phase for the clipped
stem. Rounded and square caps use the authored width and shift to the
chosen side. Native and CanvasKit preserve the contour's winding rule.
File SVG uses vector clipping or a luminance mask, and a stroke with
overlapping translucent ends composites once. Mixed open and closed
contours retain their previous behavior. The cap endpoint measure uses
sampled Bézier/arc geometry and is not proof of exact curved Path
parity. Reimporting the exported Outside mask as an editable Path is
not part of this verification.

The actual native Skia result has no exact-colour mask difference for
any Butt position or for Square Center and Inside. Round Center, Inside
and Outside have 55, 43 and 73 missing exact-colour pixels respectively
at 2×. This includes Skia antialiasing at the round tips. Square Outside
misses the 64 reference pixels at the lower-left corner. Compound
EvenOdd clipping and one half-alpha composite over overlapping caps
and stem are covered in the same Rust integration tests.

The optimized 1440 × 960 CanvasKit candidate at 2× was exercised with
real canvas clicks and Inspector Cap and Position menus, then Undo, Redo,
file-bound Save and a new process reopening the saved work. Seven
closed-stroke poses matched every exact-colour pixel. Round Outside
missed 17 and Square Outside missed 64, localized at the corners.
Chromium loading the actual exported vectors also had 69 missing
Round Center pixels. The other differences are recorded explicitly.
The same optimized candidate passed the separate built-in component
library and Canvas Play at both 1× and 2×. Its editor Wasm was
6,285,559 bytes gzip, under the unchanged 6 MiB gate by 5,897 bytes,
with zero env imports in both modules. These are measured stroke lanes,
not acceptance of all Pen stroke styles, multiple stroke paints or
platform UI. [Optimized product receipt](product-receipt.json)

## Reproduce

```sh
node docs/testing/r262-closed-strokes/offset-oracle.mjs
```

The replay opens no external URL, makes no Rust build, and leaves
measurements and oracle captures in the fixed evidence directory.

The product comparison uses the same shared Cargo target directory.

    OPENPENCIL_PEN_STROKE_CAPTURE="$PWD/target/pen-alignment-workspace/r262-r263-skia" \
      bash scripts/cargo-local-verify.sh test --locked -p op-render-export --test pen_stroke_parity -- --nocapture
    node docs/testing/r262-closed-strokes/replay-product.mjs \
      target/web-package-build target/debug/op-host-web-server \
      target/pen-alignment-workspace/r262-r263-skia target/pen-alignment-workspace/r262-r263-web
