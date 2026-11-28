# R122 · Editable SVG import reference

Pen's guest canvas imported the fixture without sign-in. It matched Chromium's
standalone SVG rendering for stacking, the non-zero `viewBox`, the rotated paths,
and the linear gradient. The local `clipPath` was the exception. Pen painted the
entire pink path that a standalone SVG renderer clips.

[Pen guest artwork](pen-artwork.png) · [Standalone Chromium SVG](browser-oracle.png) ·
[Pen editable paths and stops](pen-layer-and-stops.png) · [Pen import menu](pen-import-command.png)

## What was observed in Pen

Chrome 158.0.8127.37, 1100 × 760 CSS px at 2× DPR, dark Pen canvas at 100% zoom.
The public editor asset was `page-de931e5f62c3b46b.js`. The fixture is 1,144
bytes and its SHA-256 is `ec7dd9dff6a4aa2f96f93e93d3f36a54532f81f7cb525c01c8eaddfce7a9a829`.
The artwork crops cover exactly the authored 260 × 150 rectangle at 1:1 CSS
scale and show the editors' own backgrounds.
[Exact fixture](r122-editable-import.svg) · [Per-case receipts](receipts.json)

The profile started on `app.pen.dev` with a fresh `untitled.pen` and visible
Sign In. Trusted pointer input opened Rectangle's **Primitives** chevron and
**Import Image or SVG…**. Chrome intercepted the real file chooser and supplied
only the fixture. Both events on the chooser input were `isTrusted` and carried
the same filename, MIME and byte length. Pen showed a selected filename Frame
and `Not synced` was visible later. Its expanded Layers tree had seven Path
children, no image layer and no nested group for this fixture.
[Official Pen import workflow](https://docs.pen.dev/core-concepts/import-and-export#images)

| Case | Pen guest result | Standalone SVG behavior |
| --- | --- | --- |
| Overlapping paths | Orange covers blue in the overlap. Two separate Path rows had local boxes `(39,33,41,34)` and `(17,17,46,35)`. Direct select in the overlap selected orange. Trusted Right moved its X from `39` to `40` and Undo restored `39`, with Y/W/H unchanged. | Later painted orange covers earlier painted blue. At `(45,40)` both screenshots sample `#FF8630`. [SVG painters model](https://www.w3.org/TR/SVG2/render.html#PaintersModel) |
| Non-zero `viewBox` | A fixed 260 × 150 Frame appeared at document X/Y `−130/−75`. The colored marks cover the viewport corners. Direct selection at either teal mark selected the same visible Path row, whose local box spans `(0,0,260,150)`. The orange path's local position is `(39,33)`, not its source `(139,83)`. | The root `viewBox="100 50 260 150"` and matching viewport yield translation `(−100,−50)` at scale 1. [SVG viewBox and viewport transform](https://www.w3.org/TR/SVG2/coords.html#ViewBoxAttribute) |
| Translated/rotated group | The two colors are independently selectable as sibling Paths. Their local boxes are `(101,22,47.64,30.52)` and `(108.46,29.2,12.06,13.89)`. Both show rotation `0°`. Pen preserved the transformed shape on canvas without exposing the source group or a `30°` layer property. | The screen matrix at SVG viewport origin is `[0.866,0.5,-0.5,0.866,114,22]` for `translate(214 72) rotate(30)` after the root shift. Both normalized interior color samples match Pen. [Transform composition](https://www.w3.org/TR/css-transforms-1/#transform-rendering) |
| Two-stop linear gradient | The editable Path at `(22,98,68,22)` has a **Linear** fill. Clicking its swatch opened the stop editor with `0% / #08BB68` and `100% / #D92BFC`, each at `100%` opacity. The three interior swatches agree with standalone SVG to within one channel value. | The local gradient is a horizontal paint server in object-bounding-box units. Geometry remains the 68 × 22 path. [SVG linear gradients](https://www.w3.org/TR/SVG2/pservers.html#LinearGradientElement) |
| One local `clipPath` | Pen paints the unclipped pink `(124,93,62,36)` box. A pick at `(130,98)`, outside the intended clip, selected the Path and showed that full geometry. The root Frame's own `Clip Content` was checked, which is not an imported path clip. | The referenced `userSpaceOnUse` clip leaves `(139,101,30,20)` visible. The same `(130,98)` sample is white in the standalone crop and `#ED20B6` in Pen. [CSS Masking clip path](https://www.w3.org/TR/css-masking-1/#the-clip-path) |

Boxes above are `(x,y,w,h)` in CSS px. Art coordinates exclude each screenshot's
canvas position. The editable path and fill witnesses use the visible Inspector,
Layers tree, and trusted direct selection, not an internal Pen model.
[Pen selection, Frame clipping, and Undo](https://docs.pen.dev/core-concepts/pencil-interface)

## OpenPencil source facts

Read-only audit of `f27b7d53e403ce0373bf045231a7df0a578fddcd` with the same
importer at the coordinator's evidence commit `13de53cc000dc5d42cc72e525df3d4f7fb216a80`.
These are source findings, not OpenPencil screenshots or a new package test.

- `crates/op-editor-core/src/svg_import.rs` and `svg_import/nodes.rs` reverse
  SVG sibling lists into canonical frontmost-first order at the root and in
  nested groups. The coordinator's `overlapping_svg_siblings_paint_in_markup_order_at_each_depth`
  test covers that path. `path_node_from_svg_d` keeps localized `d`, a path node
  with a solid fill, bounds, and the provided import offset.
- `svg_import/xml.rs::compute_root_scale` uses the viewBox width and height
  and the importer's 400 px size cap. It does not consume `min-x`/`min-y` or
  produce a full viewport transform. The outer node is an unbounded Group,
  not a fixed viewport Frame. Browser file import then centers the selection
  bounds with `editor_workspace::place_imported_selection`, which can hide
  a common translation. `svg_generation_session.rs` uses the same normal
  `ImportSvg` command with an explicit origin, so caller-anchor behavior
  matters independently of browser recentering.
- `svg_import/nodes.rs::element_to_node_ctx` builds a Group for the fixture's
  two `<g>` children, inherits presentation style, and forwards the same
  scale and offset. It does not apply the group's translation or rotation.
  The retained hierarchy is separate from whether its geometry is right.
- `svg_import.rs::SKIP_TAGS` discards `<defs>`, gradient and clip elements.
  `svg_import/style.rs::resolve_svg_fill_hex` falls back to black for
  `url(...)` fills, so the fixture's gradient path would not get an editable
  gradient from this importer. The editor already has a linear-gradient fill
  representation and a primary-gradient Inspector editor. The path builder
  leaves its per-path mask unset and does not resolve `clip-path`.

## Smallest useful follow-up

Start with origin-aware coordinates and a bounded translate/rotate composition
for basic editable paths. Verify the direct importer at a known non-zero
caller anchor as well as the browser's centered placement. Bake the geometry
where needed and keep the existing editable path and grouping contract. Decide
separately whether imports should preserve explicit viewport margins as a fixed
Frame. This test does not require reproducing Pen's flat group structure or
making the two same-color corner marks share one Path as they did in this run.

A local, horizontal, object-bounding-box linear gradient is the next isolated
appearance change. The observed target is an editable fill with two stops,
not a raster or a different flat fallback. Leave local path clipping out of a
Pen-parity claim for now. The normative renderer honors it, but Pen did not
for this fixture. Other aspect-ratio modes, nested viewports and affine stacks,
gradient units/transforms, and other clip forms remain unverified.

## Replay

From the worktree root, with Node and Chrome available:

```sh
R122=docs/testing/r122-svg-import-reference
OUT="$(mktemp -d /tmp/op-r122-replay.XXXXXX)"
node "$R122/browser-oracle.mjs" "$OUT/oracle"
node "$R122/pen-reference.mjs" "$OUT/pen" picker
node "$R122/compact-receipt.mjs" "$OUT/pen/pen-picker.json" "$OUT/oracle/browser-oracle.json" > "$OUT/receipts.json"
```

The Pen probe is request-stage default-deny. It permits only public static
GETs on `app.pen.dev`, so it can load a deferred UI chunk without granting
access to application APIs. The recorded lane admitted 47 such GETs and denied
15 attempts, including telemetry and font downloads. The fixture has no text
and no external resources. The standalone oracle blocks all network and
renders the same bytes locally. Raw receipts and full screenshots from this
run are in `/tmp/op-r122.0UlaN2/{final-pen,oracle}`. No real document, credentials,
generation or auth APIs, private daemon, existing preview, compiled package,
Rust build, or target directory was used or changed by this reference run.
