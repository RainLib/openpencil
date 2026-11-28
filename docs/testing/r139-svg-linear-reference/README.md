# R139 · Pen guest SVG Linear import

Pen imported the exact shared `href="#stops"` fixture as editable Linear
fills. The off-box and non-square diagonal paints matched standalone Chromium
within one 8-bit RGB level at the measured points. The affine
`userSpaceOnUse` paint did not, even though both geometric endpoints and all
four stops survived import.

[Pen canvas](pen-artwork.png) · [Standalone Chromium SVG](chromium-artwork.png) ·
[Trusted input, copied nodes, geometry and pixel receipts](receipt.json)

## Observed

Chrome 158.0.8127.37, Pen viewport 1100 × 760 CSS px at 2× DPR and 100% canvas
zoom. A fresh `untitled.pen` showed Sign In and zero layers. With network
already offline, the trusted **Primitives → Import Image or SVG…** clicks
opened Chrome's file chooser. Its trusted `input` and `change` both carried
`linear-geometry.svg`, `image/svg+xml`, 1,155 bytes. The selected import
showed X −115, Y −69, rotation 0°, W 230, H 138 in the Inspector. The
document displayed `Not synced`.

After a blank canvas click cleared selection, the two unoccluded 8 × 8 teal
markers put the artwork origin at browser CSS (461, 311) and its size at
230 × 138. Both tracked PNGs are unresampled 460 × 276 device-pixel captures.
The standalone lane used a second disposable Chrome profile and the same SVG
bytes rendered natively, without any network. Both crops start at the
artwork's own origin.

Trusted right-clicks on the three shapes and clicks on the actual canvas
**Copy** menu item each produced one `type: path` node with an enabled
`gradientType: linear` fill. The receipt stores the decoded node from the
app-written `text/html` clipboard carrier. Only the write target was
intercepted in the page, not the application's selection or Copy command.
The system clipboard was not used. Source fractions `0, .27, .78, 1`
and colors `#08bb68, #f39027, #2255dd, #d92bfc` survived in all three
copies. Pen shortened `#2255dd` to `#25d`, the same RGB. No shape rendered
the magenta fallback. The original was accepted, so no flattened-stops
control was substituted or measured.

| Case | Copied Path box (x, y, w, h) in artwork CSS px | Copied fill (center, size.height, rotation) | Max Pen vs Chromium RGB-channel difference |
| --- | --- | --- | ---: |
| Off-box objectBoundingBox | (21, 17, 88, 34) | (.25, .125), 1, −90° | 1 |
| Non-square diagonal objectBoundingBox | (129, 17, 80, 38) | (.5499999999999999, omitted), 1.1313708498984762, −45° | 1 |
| Affine userSpaceOnUse | (56.25, 77.14999389648438, 103.75, 53.100006103515625) | (.5870361445783131, .329020792755783), 1.0383929571850306, −130.0400883206176° | 150 |

The first two Path boxes match native SVG exactly. The third matches the
native transformed screen AABB to within 0.000008 CSS px per component.
Its copied path data contains the baked slanted contour. The comparison has
seven interior device-pixel centers per path, not an all-pixel diff. At
artwork (66.75, 97.25), Pen produced RGB (158, 159, 62) and Chromium
(8, 187, 104). Away from the head clamp, at (108.25, 103.75), they produced
(131, 112, 137) and (187, 128, 88).

## Reconstructed, not directly observed

From the wire, use the copied center with any missing component set to .5,
and form endpoint delta `size.height * (-sin(rotation), -cos(rotation))`
with the angle converted to radians. The two endpoints are center ± half that
delta, in normalized box coordinates. This gives the following ramps,
rounded only in the table. The receipt retains the measured precision.

| Case | Reconstructed Pen box ramp, first → last | Native SVG paint-equivalent ramp in the same box |
| --- | --- | --- |
| Off-box | (−.25, .125) → (.75, .125) | (−.25, .125) → (.75, .125) |
| Diagonal | (.15, .90) → (.95, .10) | (.15, .90) → (.95, .10) |
| Affine | (.189542, −.004990) → (.984530, .663032) | (.173090, .307207) → (1.000982, .350834) |

For the affine case, Pen's reconstructed CSS endpoints (75.915, 76.885) and
(158.395, 112.357) are within 0.000007 CSS px of the source endpoint images.
But native SVG projects each sample after applying the **inverse** of the
composed SVG transform. Projecting onto the copied endpoint line in the
normalized axis-aligned box gives a different scalar field. Each calculation
predicts its own renderer's seven samples within one RGB level. Thus a wire
endpoint match is not enough to establish native SVG paint fidelity for this
fixture. No conclusion is drawn about other affine inputs, other gradient
kinds, or changes to the editor's fill model.

## Replay

Use Node 26 and Chrome as in the existing local CDP replays. The fixture is
read from the integration checkout and pinned by SHA-256
`e2b55d3163b05198ddde1829adf4ced381f2b98e80ab8eb171f6976763bf6c2c`.
The probe checks that digest before and after, without writing to that checkout.

```sh
FIXTURE='/Users/will/orca/workspaces/openpencil/feat-对齐pen.dev/docs/testing/r139-svg-linear-import/linear-geometry.svg'
OUT="$(mktemp -d /tmp/op-r139-svg-reference.XXXXXX)"
node docs/testing/r139-svg-linear-reference/probe.mjs "$FIXTURE" "$OUT"
```

The Pen lane reuses the R135/R138 request-stage default-deny guest allowlist.
Only public `app.pen.dev` boot GETs can pass. The probe switches both the
allowlist and Chrome to offline before opening the chooser. The tracked run
admitted 47 public boot GETs, including `page-de931e5f62c3b46b.js`, and
blocked 15 attempts. A blocked Inter font request showed a toast outside
the artwork. Full untracked browser screenshots in the scratch output
include import and the three canvas Copy menus.

No account action, existing document, preview, product source change or
Rust/Wasm build was involved. The tracked evidence is one wide guest run
and its native Chrome control. Narrow, signed-in behavior, editing after
import and OpenPencil's output are outside this lane.
