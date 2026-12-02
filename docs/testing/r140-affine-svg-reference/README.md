# R140 · Affine SVG import in Pen at 760 px

The exact R139 import reproduces at 760 CSS px. Its two artwork crops are
byte-for-byte identical to the 1100 px R139 crops, including the **150**
level affine paint difference. The additional fixture separates the units
and transform sites. In all three new cases Pen retained the stops and
followed the transformed endpoint images within **0.011 CSS px**, but
its normalized-box paint differed from the native SVG color field.

[R139 narrow Pen](r139/pen-artwork.png) · [R139 narrow Chromium](r139/chromium-artwork.png) ·
[R139 narrow receipt](r139/receipt.json)

[Isolates source](affine-isolates.svg) · [Isolates Pen](isolates/pen-artwork.png) ·
[Isolates Chromium](isolates/chromium-artwork.png) · [Isolates receipt](isolates/receipt.json)

## One observable route

- Both lanes started in a fresh signed-out Chrome 158.0.8127.37 profile
  at 760 × 760 CSS px and DPR 2. `untitled.pen` had zero layers. The
  R135/R138 public-asset allowlist admitted 47 Pen boot GETs per recorded
  lane, including `page-de931e5f62c3b46b.js`, and blocked 15 attempts.
  It was frozen and Chrome was offline before opening the chooser. The
  guest displayed `Not synced`. No account or application API was used.
- Trusted **Primitives → Import Image or SVG…** input opened the actual
  chooser. Chrome delivered trusted `input` and `change` with the
  original filename, `image/svg+xml` and exact byte count in each case.
  The 1,155-byte shared `linear-geometry.svg` was SHA-pinned to
  `e2b55d3163b05198ddde1829adf4ced381f2b98e80ab8eb171f6976763bf6c2c`.
  The 1,454-byte authored `affine-isolates.svg` was pinned to
  `0dce14bbbe848fe1556b2cad50239c30267e6db6b85e848ef5d85207256ba072`.
- At actual 100% canvas zoom, a trusted blank click cleared selection.
  In both lanes the fully visible 8 × 8 markers were at CSS (291, 311)
  and (513, 441), and all nine crop hit probes belonged to the canvas.
  The tracked captures contain the entire 230 × 138 artwork at 460 ×
  276 device pixels, unresampled. The native Chrome control used the
  same source bytes in a separate no-network profile.
- Each path was then right-clicked and the actual canvas **Copy** item
  clicked. The app's `text/html` clipboard carrier yielded one enabled
  Linear fill on each copied Path. Capture stayed in the disposable
  page and did not use the system clipboard. The originals were accepted
  without a replacement file, flattened-stops substitution, or visible
  magenta fallback.

## What the captures and wire show

On the shared R139 fixture, the copied geometry, stop values and all
sampled RGB values equal the 1100 px receipt. The off-box and non-square
diagonal controls match standalone Chromium within one level over
seven paired interior samples each. The combined affine
`userSpaceOnUse` case still differs by up to 150. At artwork CSS
(66.75, 97.25), Pen reads (158, 159, 62) and Chromium (8, 187, 104).
All three retained the four source stops through the local `href`.

The new fixture uses the same three inline stops in each case, at
`0, .42, 1` with `#1641e9, #f7be37, #16bb6e`. All fractions and
RGB values survived Copy. The boxes below are observed wire values,
rounded for display. The remainder of the table compares the
reconstructed wire endpoints and actual sampled pixels.

| Transform isolated | Copied Path box (x, y, w, h), artwork CSS px | Pen normalized start → end | Max endpoint delta from transformed source, CSS px | Max Pen−Chromium RGB-channel delta |
| --- | --- | --- | ---: | ---: |
| objectBoundingBox, only `gradientTransform` with rotation and nonuniform scale | (19, 20, 98, 35) | (.250011, .250363) → (.746475, .724725) | .01081926 | 208 |
| objectBoundingBox, only shape-group rotation and nonuniform scale | (140.947845, 17, 62.268066, 52.618080) | (.330890, .211454) → (.711678, .728366) | .00022410 | 39 |
| userSpaceOnUse, only shape-group rotation and nonuniform scale | (59.953201, 76, 93.568466, 56.540482) | (.177407, .119782) → (.762880, .774482) | .00037402 | 27 |

The box for the first Path matches native Chrome exactly. The two baked
shape boxes are within .0005 CSS px per component. Each row has seven
paired interior device-pixel centers in the receipt. RGB differences
are visible even with both renderers sampling between the first and
last stops.

| Artwork sample (CSS px) | Pen RGB | Native Chrome RGB |
| --- | --- | --- |
| Gradient transform at (90.75, 27.25), the largest delta | (230, 190, 59) | (22, 65, 233) |
| Gradient transform at (24.75, 37.75), both inside the ramp | (53, 82, 209) | (124, 189, 86) |
| Box-unit shape transform at (187.25, 39.25) | (159, 188, 76) | (198, 189, 67) |
| User-unit shape transform at (81.25, 101.75) | (195, 161, 96) | (168, 146, 118) |

## Inference and scoped recommendation

Both lanes use the same two projection tests as R139. The geometric
source points are mapped by `CTM · B · gradientTransform`, where `B`
maps normalized coordinates through the local untransformed bounding box
for objectBoundingBox and is identity for userSpaceOnUse. The effective
Pen color field projects in the final Path box using the observed
Copy center, rotation and span. Native SVG projects in the gradient's
original space after applying the inverse of the composed map. Each
model predicts its corresponding seven samples per case within one
8-bit channel level. This supports endpoint-image projection for the
tested inputs. It does not establish Pen's internal implementation or
explain the .010819 px residual in the gradient-transform case.

**Offer Pen-style placement as an explicit editable editor import
policy.** For the tested local, opaque, pad Linear cases with finite
non-degenerate geometry, map both source endpoints to physical points,
then express them in the final Path box. Store their midpoint and
distance in `boxGeometry`, their direction in the existing canonical
angle, and keep the original stops. Do not clamp an out-of-box point or
add stops to simulate it. Pass this policy from the editable picker
path rather than keying it off the presence of a filename.

Keep the existing inverse-transpose SVG appearance policy available and
the default for shared, programmatic and generation routes unless a
caller explicitly opts in. The integrated `9d980f052` path and its
paired release as documented at integration `44e0d1634` already preserve
the four stops in editable geometry and match native SVG within two RGB
levels at 760 and 1100 px on the pinned fixture. Replacing that
calculation globally would regress this verified route. Do not
reinterpret stored `.op` fills.
[Integrated R139 editor and standards receipts](../r139-svg-linear-import/README.md)

The local acceptance oracle is `check-pen-import.mjs`. Feed it the actual
file saved after a candidate editor-picker import and its registered
100% DPR2 artwork crop. It checks editable Path boxes within .001 CSS
px, both endpoints within .02 CSS px of true Pen Copy, original stops,
and interior RGB within two levels of Pen. Re-run the existing R139
Chromium-oracle replay on the SVG-appearance route, which should still
agree with Chromium rather than these Pen affine colors.

## Replay and limits

```sh
FIXTURE='/Users/will/orca/workspaces/openpencil/feat-对齐pen.dev/docs/testing/r139-svg-linear-import/linear-geometry.svg'
OUT="$(mktemp -d /tmp/op-r140-affine-svg.XXXXXX)"
DIR=docs/testing/r140-affine-svg-reference
node "$DIR/probe.mjs" "$FIXTURE" "$OUT"
node --test "$DIR/oracle.test.mjs"
node "$DIR/check-pen-import.mjs" isolates /path/to/saved.op /path/to/registered-dpr2.png
```

The last command is for a future candidate, not a measured OpenPencil
run in this lane. Two disposable live runs returned identical registered
crops and comparison values. Seven Node tests verify the receipt and crop
pairs and exercise both comparator pass and rejection paths with synthetic
`.op`-shaped data. Use `r139` in place of `isolates` to check the shared
fixture. The live probe writes full import and Copy screenshots to the
scratch output and does not edit either SVG. No product code changed.
No build, preview, account, or existing user document was used. Only the
760 px guest viewport with selection cleared for capture was measured
here. Smaller viewports, account sync, post-import edits, degenerate
transforms, other spread/interpolation modes, and other gradients remain
unmeasured.
