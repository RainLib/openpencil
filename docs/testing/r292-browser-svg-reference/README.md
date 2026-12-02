# R292 · Editable references, clips and masks in Browser SVG

The macOS desktop Browser no longer sends common same-document SVG references
and static masks straight to the raster queue. Both the full-page and element
capture paths use measured vector geometry. The generated artwork stays
editable in an ordinary saved OpenPencil document.

## Reference

The read-only reference is Pen 1.2.27, ASAR SHA-256
`bd2358de18503aeced02246c3e586f4162c692de0861938ee923748c4d14189f`.
The directly inspected members match their packed integrity hashes:

| Shipped member | Observed operation |
| --- | --- |
| `node_modules/@ha/browser-inject/src/dom-crawl.ts` 181–312 and 315–327 | Expand local `use` references for symbols, groups and individual leaves, then copy SVG paint. Member SHA-256 `0ed1ba65c5603eeb96757b340c5d1f0403f49ff8c8bde93bb12bad08077c6501`. |
| `node_modules/@ha/browser-inject/src/svg-use-expansion.ts` 12–86 and `node_modules/@ha/electron-browser-import/src/pen-capturer.ts` around 217 | Resolve external sprite references separately. These are not enabled by the local-reference implementation here. |

OpenPencil independently rebuilds supported geometry from the live tree.
No reference application code was added. Same-document resolution and the
instance coordinate model follow [SVG 2](https://www.w3.org/TR/SVG2/struct.html#UseElement).
Clip and alpha or luminance coverage are explicit layers following the
[CSS Masking model](https://www.w3.org/TR/css-masking-1/#MaskElement).

## Verified behavior

- System WebKit loads the live loopback fixture. The same production code
  captures the whole page, a containing section, a picked stroke and a picked
  masked SVG. The compiled Desktop importer saves each result. Separate
  Skia processes reopen all four documents.
- A document sprite uses nested `use`, a nonzero viewBox, an inherited
  color, and a gradient defined in another SVG in the same document. Its
  two painted instances are native paths with independent colors and
  editable strokes. The simple symbol also remains a path.
- An even-odd object-box clip and a luminance mask keep their holes. An
  alpha mask uses a separate user-space region and keeps its half-opacity.
  Each mask confines its paint to its own scope.
- After editing the imported document, an independent reopen shows that
  recoloring one instance leaves the other unchanged. Moving the mask's
  ellipse opens a new hole and restores the paint at its old location.
  The [receipt](receipt.json) includes the pixel metrics and edit checks.
- A fresh nonpersistent WebKit replay of RainLib still captures a 480 × 4549
  board. It reopens with its footer, nine vector SVGs including three
  four-path logos, and one 480 × 680 raster WebGL backdrop. The save path
  stages four font assets. The cold native editor resolves the embedded
  900-weight headline face. Other unresolved weights still fall back.

41 SVG core cases, 2 snapshot mapper SVG cases and 51 Desktop Browser tests
passed. The editor Wasm budget check passed at 6,289,040 gzip bytes under
6,291,456, with zero `env.*` imports in both modules.

## Boundaries

Unsupported artwork stays an explicitly labeled WebKit crop, not a
flattened page or a guessed vector. The fixture verifies this for an animated
SVG and a reference whose fill depends on a stylesheet selector. External
sprite files, filters, masks applied to the instance host, and other
unresolved style or paint combinations still take a fallback. Separately
loaded linked SVGs retain the existing promotion path. These replays do not
certify the full foreground desktop toolbar sequence or every website.

## Replay on macOS

```sh
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop --bin openpencil-desktop
uv run --with pillow python docs/testing/r288-browser-svg-fidelity/verify.py \
  --output target/pen-alignment-workspace/r292-svg/live
```

The replay saves `full.op`, `edited.op`, the individual picked designs, and
the browser and reopened renders in the scratch directory. For the public
site replay, follow [R289](../r289-rainlib-browser/README.md#replay-on-macos).
