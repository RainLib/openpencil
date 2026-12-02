# Inner Shadow reference

Pen's Effects + menu offers a separate Inner Shadow action. Choosing it
creates the effect, selects its row and opens the settings alongside the
Inspector. The public drawing guide distinguishes the inset on top of
the fill from the outer drop shadow. [Pen's effect guide](https://docs.pen.dev/core-concepts/drawing-and-editing#fill-stroke-and-effects).

The fresh signed-out browser was at 1298 × 900 CSS px and 2×. Before any
edit it went offline after 48 public-asset GETs. It created one 232 × 200
Rectangle, selected Inner Shadow using trusted pointer events and read
the open settings from the UI, with no existing design or signed-in
account involved.

| Observed item | Actual setting |
| --- | --- |
| Settings popover | x 802, y 620.5, w 262, h 157 CSS px |
| Color and opacity | 000000 at 25% |
| Offset | X 0, Y 4 |
| Blur | 4 |
| Spread control | Not shown |

The grey interior remained RGB 204/204/204 away from the shadow. Its
upper inner edge was 171/171/171 at the recorded sample. The point
outside the left edge stayed on the dark canvas. This measures a new
plain rectangle at 100%, not grouped nodes, mixed shaders or text.

[Before the effect](pen-before.png) · [After, including the real settings](pen-after.png) ·
[Measurements](reference.json).

## Integrated renderer result

Previously, OpenPencil could paint inset shadows on loaded SVG paths but
could drop them on ordinary rectangles and ellipses. R177 now renders
closed rectangles, rounded frames, full ellipses, polygons and supported
closed SVG paths. The ordinary content pass paints the inset over the fill
and below the stroke. R179 separately tracks creating and editing the
effect from the Inspector, which this rendering test does not exercise.

The replay opened two `.op` fixtures that differ only by the default
shadow. Chrome rendered the unselected rectangle through the production
CanvasKit editor at 1280 × 900 and 820 × 760. The macOS CLI snapshot
rendered the same `.op` files with native Skia. Each lane used zoom 100%
and 2× output. Values below show the grey channel at each distance in CSS
pixels from the upper inside edge, 80 CSS px from the left edge.

| Lane | +2 | +3 | +4 | +5 | +6 | +8 | +10 | +14 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pen | 162 | 171 | 181 | 190 | 197 | 203 | 204 | 204 |
| OpenPencil before R177 | 204 | 204 | 204 | 204 | 204 | 204 | 204 | 204 |
| OpenPencil after R177, all three lanes | 155 | 165 | 183 | 198 | 203 | 204 | 204 | 204 |

The two OpenPencil hosts match the sampled ramp. The largest deviation
from Pen at the eight shared points is 8 out of 255. All 19,580 checked
exterior RGBA pixels were unchanged in every lane, and the center
remained 204. The remaining soft-edge difference is measurable. This
replay does not establish whole-image parity, other zooms and blur
values, text and open arcs, imported spread, or the interaction and
paint order of mixed shader stacks.

[OpenPencil Web](openpencil-web.png) · [Native Skia snapshot](openpencil-native.png) ·
[Missing-effect baseline](render-baseline.json) · [Integrated replay](render-candidate.json).

The integrated replay used `6c47d2c31`. Its optimized Wasm had no
`env.*` imports and passed the 6 MiB gzip ceiling at 6,287,905 bytes.
The two receipts identify the exact Web and desktop binaries by SHA-256.

## Device-scale correction

A repeat in signed-out Pen used the same 1298 × 900 CSS px viewport,
100% zoom and default values at 1× and 2×. The soft edge stays nearly
the same width in logical CSS pixels. In OpenPencil's first renderer
patch, the mask ignored the canvas transform. With document zoom
already applied to the blur radius, ignoring the device transform made
the blur too narrow at 2×. Both Skia and CanvasKit now use the canvas
transform for this mask, without altering the stored blur value.

In a direct software CanvasKit probe, the maximum deviation at 2×
dropped from 8 to 1 channel level. The rebuilt native Skia executable
also measured at most 1 level of deviation at both 1× and 2×, with
10,076 and 19,580 exterior pixels respectively checked and unchanged.
The same result held on the optimized CanvasKit package at both widths
and both device scales, and on the latest desktop executable. Every
lane's eight shared samples were within 1 level of Pen. The GPU and
native ramps also agreed within 1 level. The unchanged exterior test
still checked all four channels. The native check was a render snapshot,
not an editor UI replay.
[Pen at 1×](pen-after-dpr1.png) · [Pen 1× receipt](reference-dpr1.json) ·
[1× combined replay](render-scale-aware-1.json) ·
[2× combined replay](render-scale-aware-2.json).

```sh
node docs/testing/r178-inner-shadow/pen.mjs target/pen-alignment-workspace/r178-pen-shadow
node docs/testing/r178-inner-shadow/render.mjs \
  target/pen-alignment-workspace/r178-render-candidate \
  target/web-package-build target/debug/op-host-web-server \
  target/debug/openpencil-desktop candidate
```

With a scale-aware package, run `render.mjs` with `scale-aware 1`
and `scale-aware 2` as the last two arguments. It requires both Web
widths and native Skia to match the chosen device scale and stay within
two levels of that scale's recorded Pen ramp.

## Real browser authoring

The optimized CanvasKit package from `25428d9e3` passed 22 document
checks per lane at 1298 × 900 and 820 × 760, both at 2×. Trusted pointer
and input events drew one rectangle and chose Inner Shadow from the
Effects add menu. They changed all five fields, discarded an Escape
draft, undid and redid each change, toggled visibility, removed and
restored the effect, and saved it with a 200 response. A fresh daemon
and browser profile opened the same saved bytes and showed the values
again. The opacity change also changed the rendered edge before Save.

The card was 262 × 157 CSS px in both lanes. At 1298 the origin was
`(802, 625.5)`, with the same horizontal placement as Pen and a 5 px
vertical difference. At 820, a pre-fix run hit the parallel-agent
menu instead of the visually overlapping Blur field. The released-size
candidate moved the card from `y595` to `y542`, above the pinned
composer. All five fields were subsequently reachable by pointer.
This is an English Web replay, not a claim about the system editor's
native focus or the still-missing header menus.
[Wide editor](authoring-wide.png) · [Compact editor](authoring-compact.png) ·
[Authoring receipt](authoring-release.json).

```sh
node docs/testing/r178-inner-shadow/authoring.mjs \
  target/pen-alignment-workspace/r186-authoring-release \
  target/web-package-build target/debug/op-host-web-server
```

## Header controls still to match

The real Pen card has two comboboxes in its 24 CSS px header row.
At 1298 × 900 the type control starts at `(814, 632.5)` and is 210 px
wide. The blend control starts at `(1028, 632.5)` and is a 24 px square.
Clicking type exposed Drop Shadow, Inner Shadow, Layer Blur, Background
Blur and Shader, with a check on the current Inner Shadow. Clicking the
droplet beside it opened a separate blend list. The visible rows include
Normal, Darken, Multiply and Screen, with further rows below the window.
Escape closed the card in both attempts. This signed-out run went
offline before drawing and did not select an alternate type or blend.

At the time of this reference, OpenPencil only had a static type title.
The type picker is verified below. The blend picker is separate.
[Type menu](pen-type-select.png) · [Blend menu](pen-blend-select.png) ·
[Pointer reference](reference-header.json).

## Pen type replacement and blend behavior

R189 used the same signed-out Chrome viewport and a fresh rectangle, then
changed actual fields and chose menu items after going offline. The authored
values were `E23F74`, opacity 65%, X 6, Y 13 and Blur 8. Reselecting Inner
Shadow changed neither its fields nor its pixels. The next Undo restored the
preceding blur edit, so selecting the current type had not added a history step.

| Action on Inner Shadow | Observed result |
| --- | --- |
| Change to Drop Shadow | Same list position, black at 25%, X 0, Y 4, Blur 4 |
| Change to Layer Blur | Same list position, editable radius 4 |
| Change to Background Blur | Same list position, editable radius 4 |
| Change to Shader | Same list position, empty source field and preset suggestions, no prior inset pixels |
| Change blend to Multiply or Screen | Same shadow fields, different pixels over the fill |

The card stayed open through each type change and its Undo. One Undo restored
all five authored values and the exact sampled pixels. In a three-row check
with two inner shadows, switching the first row left the layer blur and second
inner shadow in place. One Undo restored the original list and pixel samples.
The test establishes indexed replacement, not what every Effects + action
does in all the possible list states.

At x 470, three CSS pixels inside the top edge of the `#CCCCCC` rectangle,
Normal was RGB (218, 113, 147), Multiply (189, 105, 132) and Screen
(233, 212, 219). The selected blend did not change the center. One Undo and
Redo restored each mode's exact sampled ramp. This demonstrates compositing,
not just a displayed mode. It does not cover every blend mode, transparent
backdrops, hidden effects or shader source import. Pen documents `blendMode`
on shadows and `shader` as its own effect type. [Pen format](https://docs.pen.dev/for-developers/the-pen-format).

[Authored Normal](pen-action-normal.png) · [Multiply](pen-action-multiply.png) ·
[Drop Shadow after switching](pen-action-drop-shadow.png) ·
[Empty Shader after switching](pen-action-shader.png) ·
[Interaction and pixel receipt](effect-actions.json).

```sh
node docs/testing/r178-inner-shadow/pen.mjs \
  target/pen-alignment-workspace/r189-pen-effect-actions 2 --exercise-header
```

## Linear blend modes on actual shadows

The Pen format lists 18 modes for shadows, including `linearBurn`, `linearDodge`
and `light`. Both swatches were authored through the real signed-out editor with
the network frozen. Switching modes did not change the editable parameters.
The values below are RGB at the same point 3 CSS px inside the top edge.
[Pen format](https://docs.pen.dev/for-developers/the-pen-format).

| Shadow color and opacity | Normal | Multiply | Linear Burn | Screen | Linear Dodge |
| --- | --- | --- | --- | --- | --- |
| `#E23F74` at 65% | 218, 113, 147 | 189, 105, 132 | 189, 105, 132 | 233, 212, 219 | 255, 245, 255 |
| `#48C713` at 42% | 149, 202, 127 | 143, 185, 125 | 143, 185, 125 | 210, 221, 206 | 234, 255, 212 |

All 16 recorded locations agreed between Multiply and Linear Burn on both
swatches. Linear Dodge matched adding the premultiplied shadow to the existing
fill with channel clamping, not Screen or interpolating toward an already
clamped overlap. The two mode names remain distinct in the imported `.op`,
including after save and reopen. In the shared shadow paint path Linear Burn
uses Multiply as observed, while Linear Dodge uses native Skia's and CanvasKit's
additive compositor. These measurements do not establish Pen's behavior for
non-shadow fills, every backdrop alpha, or all shader stacks.

The compatibility and payload tests exercise all 18 stored modes. The host
tests render actual Skia and CanvasKit pixels, including a partially transparent
backdrop. The release editor opened the same five authored inner-shadow samples
in CanvasKit at 1280 × 900 and 820 × 760 and in a native Skia snapshot, all at 2×.
The first swatch is sampled at 11 depths. Web differs by at most one channel
level from Pen and native Skia by at most two. Each sample left all 19,580
checked exterior pixels and the center unchanged. This is rendering on open,
not an editor control acceptance test for mode selection. Ordered outer shadows
with shaders and blended-shadow structured export still need implementation.

The Pen reference was repeated with explicit checks on the open card. It stays
open after one Undo and one Redo for all four non-normal modes above, with the
same sampled pixels restored each time.

[First Pen swatch](pen-linear-blends.json) · [Second Pen swatch](pen-linear-blends-second.json) ·
[OpenPencil Linear Dodge](linear-dodge-web.png) · [Release pixel receipt](blend-render-release.json).

```sh
OP_PEN_SHADOW_HEX=48C713 OP_PEN_SHADOW_ALPHA=42 node docs/testing/r178-inner-shadow/pen.mjs \
  target/pen-alignment-workspace/r192-pen-second-swatch 2 --exercise-header
node docs/testing/r178-inner-shadow/render.mjs \
  target/pen-alignment-workspace/r192-render-release \
  target/web-package-build target/debug/op-host-web-server \
  target/debug/openpencil-desktop blend 2
```

## Effect type authoring in the release candidate

The integrated build at `d6d0dd4a3` passed 42 document checks per viewport at
1298 × 900 and 820 × 760, both 2×, with no outbound requests. A real pointer
opened the 210 × 24 combobox and saw all five options with the current type
checked. Keyboard input chose Drop Shadow and pointer input chose both blur
types and Shader. One Undo and one Redo preserved the active card and restored
the exact types and fields. Escape from the menu closed the card without
editing. The two blur cards were 262 × 97, and both viewports committed `13.5`
through the actual radius input. Save returned HTTP 200. A fresh daemon and
profile reopened the same saved bytes with `13.5` visible in the card again.

The empty Shader choice creates a real effect with no program. Its 262 × 85
card only shows the localized empty status. It does not match Pen's much larger
source and preset chooser. These are Web interaction results. The native
executable built and passed the shared widget tests, but a native window input
replay for this menu was not part of this check.

The optimized package was 6,256,309 gzip bytes with no `env.*` imports. The
three startup locale replays also passed with the 2,352-key catalogs. The local
4332 preview runs a separate copy of this bundle and an editable sample with
three rendered shadows and the same-document component library. The existing
4331 preview is unchanged.

[Type menu](type-menu-web-wide.png) · [Compact radius edit](radius-web-compact.png) ·
[Authoring and cold-open receipt](type-authoring-release.json).

```sh
node docs/testing/r178-inner-shadow/authoring.mjs \
  target/pen-alignment-workspace/r191-authoring-release \
  target/web-package-build target/debug/op-host-web-server --types
```

## Shadow blend selection in the release candidate

R193 and R194 integrate the document command and the floating 24 × 24 blend
picker. The menu follows the recorded Pen grouping and 112.1 × 26.6 CSS px
option bounds. At 1298 × 900 and 820 × 760, both at 2×, the actual Chrome
editor passed 45 document checks per lane. The current Normal option was
checked, all 18 modes were reachable by wheel, and the viewport-clamped list
scrolled without moving the underlying Inspector. An unused Escape closed only
the blend picker and did not change the document.

Multiply, Linear Burn, Linear Dodge, and Luminosity were selected with real
pointer input. Screen was selected with the keyboard. The change affected the
expected pixels, preserved the five edited parameters, and was reversible with
one Undo and one Redo without dismissing the card. An HTTP 200 save and a new
daemon and browser profile reopened the exact saved bytes with Linear Dodge
and all five values visible again. The sessions delivered no external network
requests.

The packaged Web build used for these checks weighs 6,264,763 bytes after gzip,
with no `env.*` imports. The 4332 local preview serves this same package for the
editable shadow and same-document component demo. The bundle swap did not
restart the server or overwrite that document. Port 4331 retained its bundle.

An isolated native macOS window also opened the Inner Shadow card through
background accessibility on the actual rectangle. The five fields and the
Normal control were present. Background opening of the native popup was not
delivered, and semantic setting did not change the visible value. This is
native card discovery, not acceptance of the native blend menu or Undo.

[Wide menu](blend-menu-web-wide.png) · [Compact menu scrolled to the last options](blend-menu-web-compact.png) ·
[Browser replay receipt](blend-authoring-release.json) · [Native card readback](native-blend-ax.json) ·
[Ordered shader and outer-shadow rendering](../r195-ordered-shadow/README.md).

```sh
node docs/testing/r178-inner-shadow/authoring.mjs \
  target/pen-alignment-workspace/r194-blend-authoring-release \
  target/web-package-build target/debug/op-host-web-server --blend
```
