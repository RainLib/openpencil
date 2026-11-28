# R141 · Public Pen prototype-link reference

The signed-out Pen editor offered **Slides**, but I did not find an
exposed way to author a hotspot or drag a route to another screen.
The visible blue badge beside the selected Frame did not draw a
connector in the tested drag. The distinction matters because
OpenPencil already has working cross-page routed Play in R120.
What it lacks is the canvas authoring gesture, and this reference does
not establish Pen's appearance for that gesture.

[Pen receipt and exact inputs](pen.json) ·
[OpenPencil source seams](source-seams.md) ·
[Local two-screen acceptance](acceptance.md)

## What the public editor exposed

On November 29, 2026 (local time), Chrome 158.0.8127.37 ran a fresh
anonymous `untitled.pen` at **1298 × 900 CSS px**, DPR 2, and 100%.
After the public static boot, the browser went offline before any
editing. The document displayed **Not synced**. I drew two ordinary
212 × 220 Frames on the same canvas, with one genuine child Rectangle
each. The Layers tree reported both parent/child pairs. This is a
two-screen synthetic design, **not two successfully authored Pen
document pages**. No existing file, sign-in, upload, or provider was
used. The receipt recorded 47 static GETs and no service deliveries.

| Guest surface | Measured behavior |
| --- | --- |
| Selected Frame A and nested Button A | The actual Inspector name field distinguished the owners. Both had the collapsible **Context** row at `[1085,133,191,22]` CSS px. Expanding it showed an editable **Context information** textarea at `[1085,161,191,56]`, not a trigger or route editor. |
| Visible badge beside Frame A | The blue asterisk had a pointer cursor near `(625,266)`. A click did not expose a route editor. A six-motion held drag over Frame B left A selected at release, with the same two painted bounds. Comparing the held and idle images found zero changed device pixels in the intervening gap. The badge's broader purpose wasn't established. |
| Button A context menu and command palette | The real child context menu contained ordinary layer actions and Settings. The palette had no result for prototype, hotspot, interaction, connector, trigger, navigate, transition or duration. **On tap** matched **Text tool**. **Link** matched only disabled component/instance detachment. |
| Guest document page discovery | The Layers panel had the two Frames, both at depth 1, with their child Rectangles at depth 2. The guest app menu did not expose a local File/Open route. Palette searches for new/add/switch page and open .pen returned no action. I did not open Dashboard or try any private entry point. |
| Slides and Present | Slides showed both Frames as numbered thumbnails with **Present** and **Export PDF**. This run opened B even with the A thumbnail selected. **Previous slide** painted A. Clicking the actual gray Rectangle inside A left A on screen. **Next slide** then painted B, and Escape returned to editing. No authored trigger, cross-page target, easing, transition chooser or duration was exposed in these states. |

[Context on the selected Frame](pen-context.png) ·
[Badge held over B](pen-badge-held.png) ·
[Slides list](pen-slides.png) ·
[B after the actual Next slide control](pen-next-slide.png)

## How the primary docs bound that result

The current public Interface and shortcut guides cover Frames, normal
selection, properties and command search. The published schema calls
document pages separate canvases and describes ordinary Frame
properties, but the reviewed schema does not specify a prototype event
or route on those nodes. A text URL field or a Browser layer URL is not
evidence for an authored cross-page design interaction.
[Interface](https://docs.pen.dev/core-concepts/pencil-interface) ·
[Keyboard shortcuts](https://docs.pen.dev/core-concepts/keyboard-shortcuts) ·
[The .pen Format](https://docs.pen.dev/for-developers/the-pen-format)

The ordered Frame thumbnails in **Slides** are a different feature.
The public guide explains frame order, previous/next controls and
presentation of a Browser layer. The file guide describes local
`.pen` opening in desktop or an IDE extension. Neither documents
the guest canvas authoring operation at issue here.
[Slides and presentations](https://docs.pen.dev/core-concepts/presentations) ·
[.pen Files](https://docs.pen.dev/core-concepts/pen-files)

This is a negative result for the tested public guest and published
guides, not a statement about signed-in, desktop, experimental, or
unpublished surfaces. The smallest useful later witness is **one real
drag in an authorized synthetic design** from the visible connector
handle of an ordinary child on page A to the real B target on another
page. Capture the enabling surface, both anchor/hit bounds, held hover
and release state, and the resulting trigger, destination and transition
controls. If a duration can be set, record the actual value and unit.
Do not use slide order as a stand-in for that observation.

## Reproduce

~~~sh
OUT="$(mktemp -d /tmp/op-r141-reference.XXXXXX)"
node docs/testing/r141-prototype-canvas-reference/pen.mjs "$OUT/raw"
node docs/testing/r141-prototype-canvas-reference/summarize.mjs "$OUT/raw" "$OUT/compact"
node docs/testing/r141-prototype-canvas-reference/verify.mjs \
  docs/testing/r141-prototype-canvas-reference/two-screen.op baseline
~~~

Use Node 22+ and Chrome. Override the browser path with
`OPENPENCIL_CHROME_BIN` if needed. The proof uses the repo's disposable
Chrome runner and the public static allowlist, then default-denies all
network delivery after boot. A change in Pen's public build can change
the result. The separate local test starts from the bare two-page
OpenPencil fixture. Its baseline was checked offline, but the proposed
connector was not implemented or run. No product build, stable preview,
native OS gesture or private Pen surface was used here.
