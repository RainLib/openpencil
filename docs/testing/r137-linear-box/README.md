# R137 · Normalized Linear geometry acceptance

The useful discriminator is paint *inside* an editable non-square Path. At
Path-local **(30, 17)** in R135’s pulled-start pose, the observed Pen sample
was **[200, 54, 240]**. The normalized box predicts **[201, 54, 240]**.
A shader using the physical handle endpoints predicts **[134, 100, 193]**.
The frozen OpenPencil angle-only renderer instead reads **[104, 121, 172]**
at that point. [R135 evidence and projection](../r135-gradient-handles/source-audit.md)

[Synthetic .pen](normalized-box.pen) · [Angle-only .op](legacy-control.op) ·
[Frozen control receipt](control.json)

The fixture uses locally authored rectangle outlines encoded as editable
Paths. Four **68 × 22** Paths carry the R135 baseline, pulled-start,
near-edge end and free end values. The start reaches `(-17,-15)`, and the
end poses finish at `(86,22)` and `(86,31)` in Path coordinates. Baseline
`center.x` and near-edge `center.y` are intentionally omitted in the raw
.pen. The fifth, **92 × 44**, is a pre-authored aspect change that retains
the pulled start’s normalized center, angle and length. It is not an
interactive resize test.

The canonical control has the same shapes, positions, angles and color
stops with no `boxGeometry`. It locks the legacy centred projection
independently of the new normalized projection. All specimens use the
opaque sRGB stop pair and offsets measured for R135.

## What the candidate replay requires

1. Use a trusted **File → Open File** picker and normal .pen loading.
   Read both registration marks to recover the real 100% camera and
   device-pixel phase. Deep-pick each isolated witness. The real Inspector
   must report `Path`, and the selection outline must follow that box.
2. At **1100 × 760** and **760 × 760**, DPR 2, sample five interior pixels
   per Path against an independent normalized dot-product oracle. The
   maximum per-channel error must be at most 2. Every off-axis specimen,
   including the resized one, must differ materially from physical-endpoint
   projection. Compare the angle-only control’s RGB at those same samples
   *exactly* with the frozen receipt.
3. Read the actual browser **Save As** bytes after the .pen picker. File
   Open intentionally unbinds the daemon’s previous document, so attach
   those unchanged downloaded bytes to a second disposable daemon. Its
   real **File → Save** must return HTTP 200. The browser’s posted document
   and the daemon’s actual disk copy must agree. No synthetic file
   submission or Save response is substituted.
4. In a third daemon and fresh Chrome profile, use the real chooser on
   that saved copy. Check the paint again and re-export to verify the
   canonical fields after the cold load. The Path stays selected after
   Save. All five keep their IDs, outlines, dimensions, type and exact
   stops. For .pen, the canonical fill must be `linear_gradient`, with
   operator degrees and optional `boxGeometry: { center: [x, y], length }`
   at their authored precision. The validation rejects float32 rounding,
   absent fields and clamping. No newer .op fields are supplied to an
   older process as a substitute for this route.
5. Run the supplied desktop binary’s real `--render-shots` entry on those
   exact on-disk Save artifacts. The headless PNG is **432 × 340**, at
   scale 2 with zero margin, and is checked by the same oracle. No live
   native input, handles, or OS window capture are exercised.

## Run with the coordinator’s prebuilt artifacts

~~~sh
OUT="$(mktemp -d /tmp/op-r137-acceptance.XXXXXX)"
node docs/testing/r137-linear-box/fixtures.mjs
node --test docs/testing/r137-linear-box/model.test.mjs
node docs/testing/r137-linear-box/browser.mjs "$OUT/web" "$PACKAGE" "$WEB_SERVER"
node docs/testing/r137-linear-box/native.mjs "$DESKTOP" "$OUT/web/browser.json" "$OUT/native"
~~~

`PACKAGE` is the supplied wasm-bindgen release package with
`op_host_web_bg.wasm`. `WEB_SERVER` and `DESKTOP` are the compatible prebuilt
`target/release/op-host-web-server` and `openpencil-desktop` binaries.
The browser verifies the served Wasm matches the supplied file’s hash.
Use a fresh output directory. Each browser phase uses a disposable
Chrome profile and OS-selected loopback port, never 4310–4318.
The request guard admits same-origin static files and the explicit local
document, selection and Save routes only. The macOS off-screen run denies
network and access to the real OpenPencil profile through `sandbox-exec`.
On other platforms, use a disposable OS profile for a release desktop,
which may rescan its profile’s imported fonts. No workspace build is
required by these replays.

## Verified in this lane

Seed generation reproduced both files byte for byte against the R135
receipt. The frozen R134 browser ran at both widths in Chrome
158.0.8127.37. Its legacy fixture passed the picker, 100% selection and
paint probes, real Save 200 and fresh-profile cold Open. All 25 sampled
RGBs per phase matched the analytical legacy oracle exactly. The
prebuilt desktop independently sampled the same browser Saves in native
Skia with the same result. [Selected Path at 760](frozen-browser-start.png) ·
[Skia off-screen frame](frozen-skia-frame.png)

The frozen browser also opened the actual raw .pen in separate profiles.
Its Save As readback retained the stops but contained **zero** normalized
geometry fields. Its displayed samples were identical to its legacy
control. The largest channel errors against the normalized oracle were
**104** for the pulled start, **74** for the near-edge end, **105** for the
free end and **102** for the resized witness, at both widths. This is an
intentional negative control, not a positive implementation result.

To regenerate the control, use the frozen R134 package identified by
`control.json` and a fresh output directory.

~~~sh
CONTROL="$(mktemp -d /tmp/op-r137-control.XXXXXX)"
node docs/testing/r137-linear-box/browser.mjs "$CONTROL/web" "$FROZEN_R134_PACKAGE" "$WEB_SERVER" frozen-r134
node docs/testing/r137-linear-box/native.mjs "$DESKTOP" "$CONTROL/web/browser.json" "$CONTROL/native"
node docs/testing/r137-linear-box/summarize-control.mjs \
  "$CONTROL/web/browser.json" "$CONTROL/native/native.json" "$CONTROL/control.json"
~~~

## Integrated release

`f650fa15c` passes in Chrome at **1100 × 760** and **760 × 760** at DPR 2.
All 150 normalized browser samples across picker, bound document and cold
reopen agree exactly with the box-projection oracle. All 50 normalized
desktop samples of those real saved files agree to within **one 8-bit
channel level**. The old angle-only control matches the frozen browser
and desktop samples exactly. At the pulled-start discriminator `(30,17)`,
the release reads `[201,54,240]` versus the signed-out Pen observation
`[200,54,240]`, not the older renderer's `[104,121,172]`.

For both widths all five Paths survived the actual Save As, bound **Save
HTTP 200**, and a new-profile open with their outlines, colors and authored
geometry. Saved negative center coordinates and spans above one are not
replaced by an approximation. The pre-authored 92 × 44 aspect witness was
tested, but not an interactive resize. The unrelated SVG import and four
stop color formats also passed their real browser regressions. The fixed
release bundle is **6,162,465** gzip bytes with zero `env.*` imports.

[Integrated receipts](integrated-receipts.json) ·
[Selected Path at 760](browser-start.png) · [Desktop Skia](skia-frame.png) ·
[Shared implementation and scope](integration.md)

The installed release does not implement editing the two white endpoints.
Interactive stop edits, transforms, other fills, additional zooms,
translucent interpolation and native window input are not verified here.
