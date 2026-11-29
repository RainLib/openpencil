# R208 · Pen Goodies Shader catalogue

The live dark-theme gallery showed 75 ordered families and 375 tiles at both
viewports. Each family has a hero and four alternatives. At 1298 × 900 two
families fit across, each with the variants beneath the hero. At 820 × 760
there is one family across and the four variants move to the hero's right.
The reference does not have the category chips from the old OpenPencil
picker. Clickable hover controls wrap independently of the family layout.

| CSS px at scroll 0 | 1298 × 900 | 820 × 760 |
| --- | --- | --- |
| Overlay | 16, 66, 1266, 768 | 16, 66, 788, 628 |
| Scroller | 17, 122, 1264, 711 | 17, 122, 786, 571 |
| ASCII Echo hero | 59.656, 214.938, 567.016, 318.938 | 46.266, 204.844, 348.688, 196.125 |
| First variant | 59.656, 594.750, 277.500, 156.094 | 415.031, 204.844, 168.344, 94.688 |
| Scroll height | 33073 | 26167 |
| Hero action layout | 2 × 2 | 1 × 4 |

The measures in [geometry.jsonl](geometry.jsonl) use x, y, width, height.
They include the scrolled first variant and the four separate button
targets. See [wide hover](wide-hover.png), [compact hover](compact-hover.png)
and the [full live order](catalog-order.json). The two captures use DPR 2.
The menu measurements alone establish labels, layout and event targets, not
whether each action authored the intended content.

## Catalogue provenance and application

The inert data in the live build of [the editor](https://app.pen.dev/) came
from the [public gallery chunk](https://app.pen.dev/_next/static/chunks/8821.8d2ef84e9bf8b659.js).
SHA-256 `f3581a082518be4cda970bab1c5c362fd095cc6dad25555ab8c27af034c7adb5`.
REA found 77 build factories in the shipped 1.713 MB artifact and only
resolved a bounded static graph. The live geometry, order and hover states
were measured separately via trusted Chrome input. The observed tiles map
to 102 distinct GLSL names, 75 editable example files, 355 unique stills
and 213 unique video resources. The [reviewed stills](reviewed-posters.json)
were fetched as unauthenticated, non-redirected public image GETs. Their
filename prefixes match the SHA-256 of the delivered bytes.

The checked-in OpenPencil index is data-only. It contains validated names,
dimensions and typed recipes, not copies of Pen's programs, posters, videos
or design examples. The Web host can stage the index as a lazy same-origin
asset. The scoped Shader Effect transaction loads a named original program
through the existing validation broker, replaces only the still-owned row,
preserves sparse overrides and commits one Undo step on success. A stale
scope, compiler failure or recipe requiring companion bitmaps does not
overwrite the authored row. This work does not itself wire the visible
gallery or implement the three other actions.

## Replay

Use the existing R196 Chrome driver with lane `wide` or `compact` and
scope `catalog-layout`. The `reviewed-static` mode admits only the
explicit public asset paths provided to it. Point the normalizer at a
recorded copy of the public chunk, not any source from a user document.

```sh
node docs/testing/r196-pen-shader-card/replay.mjs "$PWD" "$OUT" wide reviewed-static "$REVIEWED" catalog-layout
node docs/testing/r208-goodies-gallery/extract-catalog.mjs "$CHUNK" "$OUT/catalog-order.json" "$INDEX"
node docs/testing/r208-goodies-gallery/review-posters.mjs "$WIDE/receipt.json" "$COMPACT/receipt.json" "$POSTER_RECEIPT"
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib pen_shader_catalog
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib gallery_catalog
```
