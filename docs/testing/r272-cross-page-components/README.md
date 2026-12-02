# R272 · Cross-page component previews

## Observed in Pen

A signed-out scratch document used one authored variant set on Page 1. Adding an empty Page 2 did not change its thumbnail pixels. The two independently read images were each 512 × 270 and had the same SHA-256. The empty selection showed the 13 px Create Component hint at `(22, 239, 350, 19.5)`, shifting the square card from `y=243` to `y=270.5`. Clicking the off-page card created one `Frame 1` on Page 2 without adding its source group. [Pen component documentation](https://docs.pen.dev/design-systems/components#variants)

## Implementation

An on-page card still paints its node from the live canvas scene. For a visible off-page card, the scene cache resolves only the component's outer layout root, keeping inherited auto layout, variables, nested references, and images. No authoring document, camera, selection, or inactive canvas scene is changed. The temporary source scene drops after extracting the card's render subtree. Only visible cards' extracted nodes remain in the cache, and changes to the document, theme, fonts or project images invalidate them through the normal scene refresh.

The shared Components panel keeps the source card format, adds the empty-selection hint and uses the same placement path as before. Desktop Skia and Web CanvasKit both consume the same preview preparation. Imported external-library card images, native `.pen` variant round-trip, and the complete desktop window presentation are not part of this slice.

## Reproduce

```sh
node docs/testing/r272-cross-page-components/pen-reference.mjs \
  target/pen-alignment-workspace/r272-reference
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r272-cross-page-components/web-replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r272-release
```

The Pen replay creates a disposable document, and the Web replay opens a scratch copy of `cross-page.op`. The first page is saved as active, so the initial off-page thumbnail is tested before visiting its source. The fixture includes a themed variant, nested component from a third page, embedded image, text, and a component whose width is resolved by its parent.

## Evidence

| Check | Evidence |
| --- | --- |
| Pen source and empty destination | [Source page](evidence/pen-source-card.png) · [Empty page](evidence/pen-other-page-card.png) · [Measured bounds and thumbnail digest](evidence/reference.json) |
| OpenPencil cold open on an empty page | [Component grid](evidence/openpencil-off-page.png) · [Recorded live-source comparison](evidence/product.json) |
| Source edit, linked placement and reopen | [After deleting the image on the source page](evidence/openpencil-refreshed.png) · [Placed linked instance](evidence/openpencil-linked-instance.png) · [Narrow reopened document](evidence/openpencil-cold-narrow.png) |

The Web replay uses actual pointer and keyboard input at 1298 × 1029, then opens the saved document in a fresh daemon and browser and checks 820 × 760. The off-page and same-page preview pixels match exactly for both the themed variant and the auto-layout banner. The source edit removes the embedded image pixels without removing the nested reference. Clicking inserts one linked Ref on the destination and leaves other pages unchanged.

Twelve scene-cache tests, seven Components panel tests, nine native host tests and 32 locale tests passed. The native host test paints and samples real Skia pixels, including decoded image data, before and after visiting the source. It does not cover the system window or file picker.

The optimized editor Wasm is 6,287,006 bytes gzip, leaving 4,450 bytes under the existing 6 MiB limit. Both Wasm modules have zero `env.*` imports. The build reused `target/` and `target/web-package-build`, and the stable local previews were not replaced. [Release receipt](evidence/release.json)

The same optimized bundle also passes the bundled library and comments replay and the variant grid's search, drag, variant switch, save and cold insert replay. The variant replay explicitly waits for the cold locale reload to replace the pre-reload document before clicking Components or trying to focus search.
