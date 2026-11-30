# Editable Browser layers, composited backdrops and measured effects

## Reference and reconstruction

The Pen 1.2.27 layer tree for the RainLib page uses its host as the root name
and puts semantic navigation, main and footer branches directly under that
root. In the shipped `out/editor/assets/index.js` (SHA-256
`78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`),
the functions near bytes 6000526 and 6011775 first normalize the page shell
and then consider replacing a single-child wrapper with its child. Position,
ownership of visual styles, matching boxes, and explicit layer names affect
whether a wrapper survives. The shipped
`node_modules/@ha/browser-inject/src/dom-crawl.ts` also normalizes sticky
position for a whole-page walk. No Pen source is part of this implementation.

OpenPencil independently keeps the browser's measured document coordinates.
It removes paint-neutral, equal-rectangle wrappers and an equivalent body
shell, rather than deleting semantic elements or all `div` nodes. Painted,
clipped, named, padded (non-equivalent box), and separate paint-order
boundaries survive. A whole-page import uses only the hostname for the top
layer, never the full URL. A picked subtree keeps its own bounds and scope.
Text layers show a bounded text label. Editable vector frames retain the DOM
tag (`svg` or `img`) and can contain separately selected paths and shapes.

On RainLib the 680 CSS px tall canvas backdrop was previously rejected in
a 620 px viewport. The new capture leases only the identified decorative
compositor group, captures it in bounded visible tiles, and restores the
live guest. The text, sections, buttons and SVG are still native layers.
The dynamic effect becomes one explicitly named static backdrop layer, not
an animated shader or a raster copy of the page. Whole-page capture measures
the sticky navigation at rest. A picked node still measures the current
visible placement.

The search button uses `backdrop-filter: blur(8px)`. Capture keeps it as a
native background blur with radius 16, the document's representation of a
Gaussian sigma of 8. A normal `filter: blur(3px)` becomes a separate native
layer blur with radius 6. Additional filters such as backdrop saturation
are not approximated as blur. The supplied high-contrast fixture isolates
the blur from the icon and provides a pixel check after save and reopen.
For an SVG with a source-alpha drop shadow, editable vector children stay
in a group that casts from the actual rendered geometry, not the viewport
rectangle. This keeps the RainLib hand illustration's shadow transparent
away from the silhouette.

The openable document also retains the admitted browser font files. The
cold editor resolves the 900-weight RainLib headline from those assets.
Explicit local render-shots and editor export use the same validated
document faces for the duration of their render, without installing fonts
globally or enabling font parsing on the daemon's generic load path.
Other unavailable faces still use fallbacks. The receipt's optional
headline-ink comparison checks the difference made by export font loading.

Same-origin external SVG sprite instances now have an editable path for
supported visible geometry and SVG paint. The fixture in
[`r288-browser-svg-fidelity`](../r288-browser-svg-fidelity) exercises shared
symbols, local nested references inside external sprites, two separately
painted instances, edit isolation and two honest raster cases. Unresolved
references, unrepresentable external style or effects, and restricted
re-reads stay on the existing bounded fallback path. Vector layer capture
here is separate from point-edit gestures in the editor.

## Replay

Use macOS, the integration worktree's existing Cargo target, and a fresh
scratch destination. The witness uses a standalone, nonpersistent WebKit
guest and does not modify an open design document.

```sh
out="$PWD/target/pen-alignment-workspace/r294-browser-effects"
mkdir -p "$out/short-final" "$out/scrolled-final" "$out/structure" "$out/blur"
OP_BROWSER_WITNESS_HEIGHT=620 swift docs/testing/r289-rainlib-browser/verify_live.swift \
  https://blog.rainlib.com/ "$out/short-final" --single
OP_BROWSER_WITNESS_SCROLL=142 swift docs/testing/r289-rainlib-browser/verify_live.swift \
  https://blog.rainlib.com/ "$out/scrolled-final" --single
```

Serve this fixture directory on a scratch loopback port. With `fixture_url`
set to its `http://127.0.0.1:<port>` origin, run these:

```sh
OP_BROWSER_WITNESS_SCROLL=142 swift docs/testing/r289-rainlib-browser/verify_live.swift \
  "$fixture_url/structure.html" "$out/structure" --single --tree
swift docs/testing/r289-rainlib-browser/verify_live.swift \
  "$fixture_url/fixture.html" "$out/blur" --single
OP_BROWSER_BACKDROP_TILES="$out/short-final" \
  bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop replay_real_webkit_tiles_into_the_native_capture_payload
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop
for name in short-final scrolled-final blur; do
  dir="$out/$name"
  wire="$dir/host.wire"
  if [ "$name" = short-final ]; then wire="$dir/native-tiles.wire"; fi
  OP_BROWSER_CAPTURE_REPLAY_WIRE="$wire" OP_BROWSER_CAPTURE_REPLAY_OP="$dir/rainlib.op" \
    bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
    --bin openpencil-desktop replay_live_browser_witness_into_saved_design
  OPENPENCIL_DEV_PROFILE_DIR="$(mktemp -d "$dir/cold.XXXXXX")" \
    target/debug/openpencil-desktop --render-shots "$dir/rainlib.op" "$dir/skia" 1 --full-content
done
uv run --no-project --with pillow python docs/testing/r294-browser-effects/verify.py "$out"
```

An optional 480×848 Chromium screenshot of `fixture.html` saved as
`$out/blur/chromium.png` adds an independent color comparison across the
blurred edge. A bare, nonvisible WebKit snapshot can omit backdrop-filter
composition, so it is not used as that reference. The standalone verifier
writes `receipt.json` and a side-by-side RainLib comparison. The live and
saved hero are different animation frames. The measured import retains the
entire finite page, not an infinite/lazily appended feed.
