# R134 · Compact professional sidebar boundary

## Live reference

The trials used fresh signed-out Pen profiles at 720 CSS px high and DPR 2.
After public boot they ran offline in unsynced disposable documents. Widths
and hit targets came from rendered DOM. Sidebar toggles, resize drags and the
Rectangle probe used trusted pointer input. No user preference or document
was read. [Measured receipt](professional-sidebar-r134-reference.json)

| Width | Sidebar right / working anchor | Tool rail right | Full Inspector with a wide-start Rectangle selected |
| --- | ---: | ---: | --- |
| 548 | 386 | 430 | Hidden |
| 562 | 386 | 430 | Hidden |
| 600 | 386 | 430 | Hidden |
| 640 | 386 | 430 | Hidden |
| 767 | 386 | 430 | Hidden |
| 768 | 386 | 430 | x539, width 221 |
| 820 | 386 | 430 | x591, width 221 |
| 442 | 386 | 430 | Hidden |
| 441 | 385 | 429 | Hidden |

The open default is x8 and 378 px wide. The sampled cold starts at 548, 562,
768, 820 and 1100 showed a closed rail with its width still at 378. The
trusted Sidebar click opens it, closing puts the working anchor at 0 and
tools at x8–44, and reopening restores the effective open edge. This change
does not change OpenPencil's existing initial-open preference.

The backing Pen canvas spans the viewport from x0. At 562 the working
anchor is x386, but the real resize grip occupies [386,394) in the panel
body's y-range. Trusted presses at x384 and x390, y590, did not pick the
Rectangle under the rail and grip. The next press at x395 selected it. At
y265 the tool rail occupies x394–430. This distinguishes the layout anchor
from the first available canvas pixel when a local control covers it.

The observed open edge is consistent with
`min(preferred width + 8, max(0, viewport width - 56))`. Under 442 px it
leaves the 8 px gap, 36 px tools, and 12 px trailing room. At viewport 64
the card has zero body width, with anchor x8. At 63 the anchor is x7 and at
56 it is x0. A trusted drag from x390 to x322 made the card 310 px wide.
That narrower preference survived toggles and resizing. A later 488 px
preference displayed as 484 at viewport 548 and recovered at 1100. At 1100,
the measured drag extremes were 280 and 700 px. A 700 px preference appears
as 498 at 562 and restores to 700 when space returns. These are observed
runtime limits. The drag starts from the preference, not the clipped card.
With a 560 px preference currently painted at 498, dragging 20 px right
kept the 498 px body and restored to 580 px at 1100. The public changelog
confirms resizing, but neither it nor
the interface guide gives a numeric clamp. [Pen changelog](https://www.pen.dev/changelog) ·
[Pen interface guide](https://docs.pen.dev/core-concepts/pencil-interface)

## Shared geometry

The shared professional layout clamps the effective sidebar right edge
while preserving the stored width. Paint, hit-testing, both hosts' canvas
geometry, the tool rail, and accessibility read the resulting band. The
same reserve is taken from the existing right edge if the Inspector is
Full. An in-range sidebar and the 221 px Inspector therefore match the
default Pen measurements at 768 and 820 without moving the Inspector.

With a manually widened 560 px sidebar and a Full Inspector, Pen allows
the rails to compete. At 820 the toolbar extends to x612 while the
Inspector starts at x591. At 768 Pen starts the Inspector at x568 and its
right edge is off-screen. OpenPencil keeps the existing Inspector anchor
and leaves the working band usable. That intentional difference is not
presented as a Pen clamp. Native retains its 240–560 px drag preference
range. A professional drag starts from the preference so widening a
clipped rail cannot accidentally save a smaller width. An unclipped drag
behaves as before. No new Web drag control or session
settings write was added. Nonprofessional and touch layout paths are
unchanged. Below the toolbar's existing fit limit, the professional
toolbar no longer exposes a hidden hit or accessibility anchor. It does
not copy Pen's clipped tool overflow at an artificial width of 40 px.

No camera transform, layer action or Shader source changed. The R130
example still uses the preselection band. At 562 its expected projected
centre is now x500 instead of x488. The Pen document's world origin remains
different and was not copied. At 760 the centre stays x599.

## Verification and handoff

The pre-R134, R130-integrated Wasm
`308c794e04e09fa536cdb9f57b0dd97db5940085d089d8c72fd3e7f654ef48cf`
passed the private baseline replay over 12 widths. The old reported
canvas/tool edges at 562 were 362/406, the centred Shader landed at x488,
and a real x384 press leaked through to the Rectangle. At 768 with the
Inspector full, the old edges were 339/383. The old R130 Shader lane also
passed insertion, moving paint and one Undo. An early baseline attempt
read the sidebar while it was animating at 820. The replay now waits for
the settled shared edge before sampling and the repeat passed.
The new absolute Shader check rejected the old bundle at 562 with the
observed `(362, 406)` edges.

Use supplied prebuilt assets and a new output directory. Each replay
starts a private Chrome and daemon on an OS-selected loopback port and
rejects 4310–4318. Add `--baseline` to the first command only when using
the old R130 bundle. The focused R130 check is opt-in so its previous lanes
still replay against their original packages.

```sh
OUT="$(mktemp -d /tmp/op-r134-replay.XXXXXX)"
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/professional_sidebar_replay.py \
  --daemon "$WEB_SERVER" --bundle "$INTEGRATION_PACKAGE" --out "$OUT/sidebar"
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/responsive_inspector_replay.py \
  --daemon "$WEB_SERVER" --bundle "$INTEGRATION_PACKAGE" \
  --out "$OUT/shader" --case shader562 --expect-r134
```

The build owner can run `editor_workspace_tests` and
`a_shader_example_inserts_once_in_the_existing_camera_and_selects_the_frame`
in `op-editor-ui` and
`a_clipped_sidebar_drag_uses_the_saved_width_not_the_painted_width` in the
existing native test configuration. The focused Rust coverage
checks the 442 and 768 boundaries, degenerate sizes, saved width recovery,
actual tool paint, AX bounds and body ownership, and cursor-anchored zoom
without changing the document pose. The child ran the static gates and
the prebuilt browser controls only. No candidate Rust or Wasm was built.
Standalone formatting, file length, widget boundary and diff checks passed.
The child's old base already reports 3,558 duplicate host lines against
3,550. Applied to a scratch source snapshot of integration head
`ad7e4c10c`, the R134 source preserved the passing count of 3,527. No
baseline was changed. The application check found no cherry-pick overlap
with that integration head.
Raw scratch receipts and PNGs are under `/tmp/op-r134-sidebar.tENj9v`.

## Integrated result

At the same 100% authored camera, the **562 × 720** insertion centre is
now **(500, 360)**, from **(488, 360)** before R134. At **760 × 720** it
stays **(599, 360)**. The live Pen badge centres are x500 and x599. The
Shader art, world origin, first-open preference and complete chrome are
not the same. [Pen at 562](r128-r132-integration/pen-562-selected.png) ·
[Integrated OpenPencil at 562](professional-sidebar-r134-562.png)

Chrome passed all 12 sidebar widths, the five stricter responsive Inspector
and Shader lanes, actual painted animation, File → Save HTTP 200, the cold
reopen in a different profile and daemon, and one Undo. In the 562 sidebar
test the x384 press stayed in the sidebar and x395 picked the Rectangle.
The test confirmed paint in both regions and did not move the document.
The shared Rust tests plus the Native Skia menu suite passed **50 test
executions** on the one existing `target`. The optimized Web release,
which includes R129 Settings and snapping, is **6,146,655 gzip bytes**
with zero `env.*` imports. No prior preview was replaced.

The **4318** loopback preview uses that exact release and a copied animation
sample. Fresh Chrome downloaded the verified Wasm and painted the actual
moving animation. The preview inspection did not write the sample file.
[Open in Chrome](http://127.0.0.1:4318/) ·
[Integrated machine receipts](professional-sidebar-r134-integrated.json) ·
[Settings and snapping verification](r129-context-settings/implementation.md#integrated-build-and-actual-browser-result)
