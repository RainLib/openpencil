# R126 and R127 · Integration browser and native results

The Rust release-compiled diagnostic bundle was bound into the normal
CanvasKit editor and staged with the complete locale catalog. Both
product replays passed against the **same** wasm
`b86cf9b3634b654140081508b7773ec3e11f287c43d5e0c2e3311e91adc287c4`.
This is not the final size-gated Web package.

## R126 Add flex layout

At 1298 × 1029, operated a Layers pointer command and its keyboard menu
equivalent. At 820 × 760, repeated with Shift+A and a pointer command.
Both the single Rectangle wrapper and the existing Frame conversion
passed the expected structural, selection, one Undo/Redo and on-disk
File Save checks on a disposable copy. The native GL-feature widget tests
also resolved the new content-sized box and original child sizes/positions.
R8 also passed the old pointer anchor, nested Rename, Escape focus,
reduced motion and editable SVG paths at both widths. The root now has
height 454 CSS px, matching the sampled Pen root's height. The submenu
contents still differ.
The scope does not include arbitrary nested, overlapping, empty, rotated,
mixed, or flow-existing selections.

[Real compact Flex result](flex-narrow.png) · [Implementation limits and replay](../r126-add-flex/README.md)

## R127 primary Linear editor

Both 1100 × 760 and 760 × 760 at DPR 2 passed: the authored live thumbnail,
position, hex and opacity editing, draft versus commit, Tab and Shift+Tab,
rail insert and in-gesture pixel changes, one Undo for the insertion plus
drag, independent plus/undo, nested RGB editing, nested Escape, and
outside selection semantics. The new entry and existing fill-type
chevron have disjoint hit regions. The shared UI test covers both, and
the Web replay drives the new entry. Other gradient types, secondary fills
and canvas gradient guides are not claimed equivalent.

The narrow replay deliberately Space-pans the design 200 CSS px left,
then samples its actual interior clear of both popovers. The original
sampling points were covered by the popover, not by a broken opacity
transition. The replay also verifies the pan itself preserves selection,
reselects the same Path after measuring the clean artwork, and doesn't
save or mutate the isolated input file.

[Real compact Linear editor](gradient-narrow.png) · [Comparison and replay](../r127-primary-gradient-inspector/README.md)

## Gates and scope

- R126 core 6, R127 core/UI 8, Native editor menus 24, and i18n 31
  tests passed, along with 339 property-panel filter executions. All 15
  locale catalogs have 2,305 keys.
- The widget boundary and duplicates ratchet passed at 3,539 duplicated
  native/Web lines against the existing ceiling of 3,550. The next final
  build must rerun both replays and the unchanged 6 MiB gzip ceiling.
- The first optimized combined package was 6,308,242 gzip bytes and
  had zero `env.*` imports. It is 16,786 bytes above the 6,291,456-byte
  ceiling. Additional merge/reorder passes increased the test output to
  6,388,080 bytes and were not adopted. R132 owns the deferred product
  asset optimization. No previously running preview has been replaced.

[Integration receipts](receipts.json)
