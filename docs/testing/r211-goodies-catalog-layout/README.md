# R211 · Shader catalogue geometry handoff

The two R208 receipts show 75 ordered families with five tiles each. The
wide catalogue has two families per row, each with its hero above its
variants. The compact catalogue has one family per row, with the hero
and the variant grid next to each other. Within a family, the four
variants remain row-major at both widths.

## Integration

Register `goodies_pen_catalog_layout` alongside Goodies. The worker
module and sibling tests deliberately do not edit that wiring.

- Pass screen-space panel bounds, the current registry's family count,
  and the requested scroll offset to `CatalogLayout::new`. Read the
  clamped `scroll`, `max_scroll`, and total `scroll_height` from it.
  `viewport` includes the 10 px right scrollbar reserve, while `clip`
  excludes it. The title bar and the scrollbar do not scroll.
- Iterate `visible_families()` for painting. `family(index)` also
  returns offscreen bounds for keyboard navigation. Draw the heading in
  `title` and the media in `hero` / `variants`. Caption rects are
  reserved space, not glyph bounds. Rects already include the scroll
  offset. Use `clipped(rect)` for exposed accessibility bounds and
  `tile_at(point)` for media hits. For keyboard reveal, pass the raw
  focus rect to `scroll_to_reveal` and rebuild with the returned offset.
- Once hover or focus reveals a menu, use `actions(index, tile)` for
  the frame and button rects. `Action::ALL` is Example, AddFill, Effect,
  CopyFill, the order for both layouts. Only query `action_at` for a
  revealed menu. It rejects gaps and off-clip points. The caller can
  use the menu frame to consume clicks in its padding without activating
  the underlying preview. Menu visibility and action availability are
  owned by the caller.

## Reference anchors

Rects are viewport CSS px, in `[x, y, width, height]` order.

| At scroll 0 | Wide 1298 × 900 | Compact 820 × 760 |
| --- | --- | --- |
| Panel | [16, 66, 1266, 768] | [16, 66, 788, 628] |
| Scroller | [17, 122, 1264, 711] | [17, 122, 786, 571] |
| Content grid | [25, 130, 1238, 33057.281] | [25, 130, 760, 26151.156] |
| ASCII Echo title | [59.656, 164.656, 567.016, 28] | [46.266, 154, 717.469, 30.844] |
| Hero | [59.656, 214.938, 567.016, 318.938] | [46.266, 204.844, 348.688, 196.125] |
| Shader only | [59.656, 594.750, 277.500, 156.094] | [415.031, 204.844, 168.344, 94.688] |
| Detail | [349.156, 594.750, 277.516, 156.094] | [595.375, 204.844, 168.359, 94.688] |
| Alternate palette | [59.656, 787.969, 277.500, 156.094] | [415.031, 336.656, 168.344, 94.688] |
| Dense pattern | [349.156, 787.969, 277.516, 156.094] | [595.375, 336.656, 168.359, 94.688] |
| Scroll extent / derived max | 33073 / 32362 | 26167 / 25596 |

The wide hero menu has two 20 px rows with two buttons in each row.
Button positions are x 67.656 / 344.156 and y 483.875 / 505.875. The
compact hero menu has four 20 px rows, x 54.266 and y 306.969, 328.969,
350.969, 372.969. Both use 4 px from the tile bottom and sides, 4 px
inside the menu frame, and 2 px button gaps. R144 also shows the
four-row detail menu with 20 px rows at 1298 × 1029 and 16 px rows at
760 × 760. At the observed wide scroll offset of 383, **Shader only**
moves from y 594.750 to y 211.750. The compact receipt remained at zero.

The model fits the measured 8 px scroller padding, responsive grid
padding and gaps, 16:9 media, and 1/64 px grid tracks. The 40.875 px
hero reserve, 37.125 px after the first variant image row, and 23.125 px
after the last reproduce the measured family heights across the full
inventory. Treating the first variant row as 23.125 px of caption space
plus gap is inferred. The initial change fitted the switches between its
two observed widths. [R216](../r216-goodies-motion/README.md#responsive-layout)
later measured the actual container edges on both sides of five transitions
and replaced the fitted constants, including 1,200 px content width and
the 520/800 px menu column switches. It also checks that the R208 anchors
still match.

## Verification

Sources are the checked-in [R208 rectangles](../r208-goodies-gallery/geometry.jsonl),
[R208 live order](../r208-goodies-gallery/catalog-order.json), and
`docs/testing/r144-goodies-effect-reference/reference.json`.
Independent arithmetic checked 78 recorded rectangle observations
against the model within 0.001 CSS px, including offscreen Tube
positions, both hero menus, the scrolled wide case, and the two R144
detail menus. It also checked the two R208 total scroll extents.

The integration checkout runs the layout only in tests for now. All eight
tests in the `goodies_pen_catalog_layout` filter passed using the fixed
workspace target. The picker still uses the old visible catalogue. The
model does not establish product paint or pointer parity until it replaces
that wiring and the result is replayed in both viewports.
