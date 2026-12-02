# R150 · Paste here uses copy-time layout bounds

Pen anchors plain Text to its typographic layout origin and a sized Frame
to its own layout origin. A rotated Rectangle anchors the transformed
outer box, not its serialized local top-left. A mixed selection still moves
together by one delta and pastes at the front of the page.

[Wide Pen receipt](pen-1298.json) · [Compact Pen receipt](pen-760.json) ·
[Wide text crop](1298-text-pasted.png) · [Compact rotated crop](760-rotated-pasted.png)

## Direct reference

Two fresh signed-out guest documents at 1298 × 1029 and 760 × 760 CSS px,
DPR 2 and 100% zoom. The app's real Text tool first loaded a public Inter
font through the boot allowlist. An earlier cold offline attempt gave Text
W=1/H=0, so it was not used as layout or paint evidence. The final guest
accepted only 48 public GETs per width, including that font, and went
offline before all Copy and Paste here gestures. No application/provider
request passed the fence. Clipboard input came from trusted Layers Copy
into the page-local buffer, not the OS clipboard. The compact Inspector
was deliberately disclosed with the sidebar closed to set the rotation,
then the sidebar was reopened before observing Copy and Paste.

| Source | Wide click in document space and observed cloned geometry | Compact click in document space and observed cloned geometry |
| --- | --- | --- |
| Intrinsic Text | Click (160, −279.5), wire origin (160, −279.5). Inspector layout 55 × 19. | Click (216, −157), wire origin (216, −157). No full Inspector with sidebar open. |
| Sized Frame with child | Click and frame origin (155, −81.5). Child stayed at local (26, 26), 39 × 27. | Click and frame origin (228, −64). Child stayed at local (14, 29), 36 × 26. |
| 30° Rectangle | Click (145, 105.5). Wire corner (145, 151.5). Envelope minimum matches click. | Click (224, 112). Wire corner (224, 141). Envelope minimum matches click. |
| Frame + Text + turned Rectangle | Click (145, −84.5), copied union minimum (−155, −287), all three offsets (+300, +202.5). | Click (232, 85), copied union minimum (55.635263, −156), all three offsets (+176.364737, +241). |

The Text wire has neither authored width nor height. Its 52 × 15 white
glyph pixels start (+1.5, +4) CSS px from the click at both widths. That
rules out positioning by a tight glyph box. The Frame's copied child has
a fresh ID and unchanged relative coordinates and content. The Frame is a
level-1 page child even when the pasted subtree is collapsed in Layers.

For the Rectangle, Pen stores the already-turned local corner and reports
approximately −330° before Paste and +30° after Paste. These are equivalent
angles. Transforming the four corners about the serialized corner with the
Pen angle convention gives the point in the table. The first solid-color
pixel lies (+0.5, +0.5) CSS px inside that envelope at both widths. The
unrotated corner would miss by 46 px wide and 29 px compact. This is
a filled Rectangle without strokes, rounded corners, or effects, so this
trial does not distinguish a transformed layout envelope from a painted
envelope that happens to have the same limits.

All eight activations read the synthetic page clipboard once under user
activation, closed the menu, minted and selected fresh root IDs, and left
all fields of the original Copy wire unchanged. The mixed roots came to the
front in reverse payload order, while their relative geometry survived.
After reselecting the new roots, one normal Undo restored the original
outline and cleared the pasted selection. The independent ruler registered
unchanged camera before and after. Focus after a Layers-sourced trial did
not always go to BODY in Pen. The product leaves R147's existing Canvas
focus return unchanged.

## Scoped change

Keyboard document Copy and the real Layers Copy action share the active
host scene in native and Web. At Copy time, the document clipboard stores
an optional resolved union tied to the exact copied roots. Text contributes
its scene layout box, a finite sized free-layout Frame its own scene box
and a plain turned Rectangle the AABB of its four layout corners under
the existing scene transform. The latter uses OpenPencil's own centre
pivot, not Pen's different wire coordinates. Unturned literal Rectangles
keep their existing R147 f64 authored-box path without needing a scene.

Paste still uses one shared delta computed against the original context
point. Only cloned roots translate. Child poses, stack order, clipboard
content, ID allocator, normal Undo and collaboration gates retain their
existing paths. Missing or unsupported bounds decline only Paste here,
not ordinary Copy or Paste.

Out of scope are individually copied nested nodes, flipped nodes, turned
Text or Frames, transformed paint outsets and rounded turned corners,
auto-layout or reusable Frame anchors, new Cut behavior and external
clipboard formats. The workflow measures a contained child in a clipped
Frame. It does not establish whether Pen uses overflow beyond an unclipped
Frame, a nested ancestor transform, or painted outsets on rotation.

## Reproduce and verify

```sh
R150=docs/testing/r150-paste-bounds
OUT="$(mktemp -d /tmp/op-r150-check.XXXXXX)"
node "$R150/pen.mjs" "$OUT/pen"
node --test "$R150/oracle.test.mjs" docs/testing/r147-paste-here-reference/oracle.test.mjs
node "$R150/openpencil.mjs" "$OUT/predecessor" "$R147_PACKAGE" "$WEB_SERVER" baseline
node "$R150/openpencil.mjs" "$OUT/candidate" "$PACKAGE" "$WEB_SERVER" candidate
```

The supplied R147 release package was exercised at both widths on new
loopback ports. Text, Frame, rotated Rectangle and the mixed selection
all declined without a document write. The separately drawn unturned
Rectangle pasted at the original point and undid once in each lane.
This validates the harness and predecessor gap, not the unbuilt candidate.
[Web predecessor receipt](web-baseline.json)

```sh
# Integrator only, reusing the established fixed target.
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core canvas_paste_here
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --test editor_menus paste_here
bash tools/check-widget-boundary.sh
```

R150 is based on `fd039ef47`. Keep the integrated R147 authored-child-list
clone fix `81ad2cecf` when applying the worker commit.

## Integrated result

Actual Chrome at both widths passed all eight expanded placements and
both unturned-Rectangle controls. The browser replay registered the
painted canvas and verified the intended origin to within 0.51 CSS px.
For each case it verified the cloned authored fields, fresh root and
child IDs, relative child geometry, front stacking, intact originals,
and one Undo. Neither browser lane read the operating system clipboard.
The fixed-target Rust tree passed 1,680 editor-core tests and all 30
native Skia host editor-menu tests. These host tests do not establish
OS-window pointer fidelity. The actual measure differs from Pen's wire
coordinates for rotation because OpenPencil stores the center-pivot pose.
[Integrated two-width receipt](web-release.json)

The later combined package, which also ships Browser presentation and
ASCII Motion reference sources, passed the same expanded placements and
Rectangle controls at both widths. [Combined package receipt](combined-release.json).
