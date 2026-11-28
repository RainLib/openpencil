# R139 · Keep an imported SVG Linear gradient editable

The predecessor already painted the three fixture ramps within two RGB
levels of native Chromium SVG at the sampled locations. It did so with an
angle-only centered line. A four-stop off-box ramp became five stops, and
the affine `userSpaceOnUse` ramp became six. Those extra stops recorded how
the ramp happened to cross its initial bounds, not the source's edit points.

`9d980f052` carries the original four stops and a placed Linear geometry
instead. The original R122 horizontal Path now imports with the top-edge
guide observed in Pen, at local `(0,0) → (68,0)`, without changing the
sampled paint. This connects real SVG import to the same endpoint format
used by `.pen` import, not a forced handle drawing over angle-only paint.
[Measured R122/R135 Path](../r135-gradient-handles/README.md)

For general SVGs the importer preserves the scalar field in the final
Path's box. After baking `gradientTransform`, bounding-box scale and layer
transforms, it maps the gradient normal by the inverse transpose. The
stored center corresponds to the transformed midpoint. Normalizing the
two physical points alone would tilt the painted lines on the skewed
witness. Source-relative paint servers remain local fragments only.
[SVG 2 linear gradient units and transforms](https://www.w3.org/TR/SVG2/pservers.html#LinearGradientElement)

## Verified

| Witness | Old imported stops | Placed import | Maximum RGB error against Chromium SVG |
| --- | ---: | --- | ---: |
| Off-box objectBoundingBox | 5 | 4 stops, center `(0.25,0.125)`, length `1` | 1 |
| Non-square diagonal | 4 | 4 original stops, center `(0.55,0.5)`, direction `45°` | 1 |
| Skewed userSpaceOnUse plus gradientTransform | 6 | 4 stops, independent center and length | 2 |

Chrome at 1100 and 760 CSS px, both DPR 2, used the real **Import Image or
SVG** chooser on the unchanged fixture. All five layers remained Paths, and
both real Saves returned HTTP 200. Fresh managed sessions loaded the saved
center, span, angle and stops unchanged. All 28 interior samples from those
actual saved files matched the mounted Web samples exactly in Skia, using
the unchanged R137 headless paint path. Native window input was not tested.
The R122 art, vector selection, arrow move, Undo, Save and cold load also
passed, with the exact previous crop diff counts.

The fixed-target package measured **6,168,624 gzip bytes** and had zero
`env.*` imports. Current `.op` files without placement are not migrated.
This proves Chromium paint and preservation of authored edit points in
the supported SVG subset, plus Pen's measured horizontal baseline. It does
not yet establish Pen parity for the diagonal or skewed SVG import. Repeat,
reflect, radial, external paint servers and new color interpolation modes
are outside the verified scope.

[Exact fixture](linear-geometry.svg) · [Receipts](receipts.json) ·
[Native Chromium SVG](chromium-svg.png) · [OpenPencil at 760](openpencil-narrow.png)

```sh
OUT="$PWD/target/pen-alignment-r139/check"
node docs/testing/r139-svg-linear-import/replay.mjs "$OUT" "$PACKAGE" "$WEB_SERVER"
node docs/testing/r139-svg-linear-import/native.mjs "$OUT" "$DESKTOP" "$OUT/skia"
```

Use a new output path. An optional `predecessor` mode accepts only the
recorded R136 package, both for editable geometry and for paint comparison.
